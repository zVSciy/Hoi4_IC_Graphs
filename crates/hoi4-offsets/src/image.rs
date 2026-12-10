//! A 64-bit PE image laid out as Windows maps it, so that an index into the
//! bytes is an RVA.

use std::{collections::BTreeMap, ops::Range};

use iced_x86::{Decoder, DecoderOptions, Instruction};
use memchr::memmem;

use crate::Error;

pub struct Image {
    bytes: Vec<u8>,
    text: Range<usize>,
    /// `.pdata`: begin and end of every function (part), sorted by begin,
    /// with the RVA of its unwind info.
    functions: Vec<(u32, u32, u32)>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

struct Section {
    name: [u8; 8],
    address: usize,
    virtual_size: usize,
    raw_offset: usize,
    raw_size: usize,
}

struct Headers {
    image_size: usize,
    headers_size: usize,
    exceptions: Range<usize>,
    sections: Vec<Section>,
}

impl Headers {
    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.get(..2)? != b"MZ" {
            return None;
        }
        let pe = u32_at(bytes, 0x3c)? as usize;
        if bytes.get(pe..pe + 4)? != b"PE\0\0" || u16_at(bytes, pe + 4)? != 0x8664 {
            return None;
        }
        let section_count = usize::from(u16_at(bytes, pe + 6)?);
        let optional = pe + 24;
        let table = optional + usize::from(u16_at(bytes, pe + 20)?);
        // Data directory 3 is the exception table (.pdata).
        let exceptions = u32_at(bytes, optional + 112 + 3 * 8)? as usize;
        let exceptions_size = u32_at(bytes, optional + 112 + 3 * 8 + 4)? as usize;
        let sections = (0..section_count)
            .map(|i| {
                let at = table + i * 40;
                Some(Section {
                    name: bytes.get(at..at + 8)?.try_into().ok()?,
                    virtual_size: u32_at(bytes, at + 8)? as usize,
                    address: u32_at(bytes, at + 12)? as usize,
                    raw_size: u32_at(bytes, at + 16)? as usize,
                    raw_offset: u32_at(bytes, at + 20)? as usize,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            image_size: u32_at(bytes, optional + 56)? as usize,
            headers_size: u32_at(bytes, optional + 60)? as usize,
            exceptions: exceptions..exceptions.checked_add(exceptions_size)?,
            sections,
        })
    }
}

/// `SizeOfImage` from the headers of a mapped or on-disk image.
pub fn image_size(headers: &[u8]) -> Option<usize> {
    Some(Headers::parse(headers)?.image_size)
}

impl Image {
    /// From the contents of an `.exe` file.
    pub fn from_file(file: &[u8]) -> Result<Self, Error> {
        let headers = Headers::parse(file).ok_or(Error::NotAnExe)?;
        // A real hoi4.exe is about 60 MB; do not trust absurd headers.
        if headers.image_size > 1 << 30 {
            return Err(Error::NotAnExe);
        }
        let mut bytes = vec![0; headers.image_size];
        let mut copy = |from: usize, to: usize, len: usize| {
            let len = len
                .min(file.len().saturating_sub(from))
                .min(bytes.len().saturating_sub(to));
            if len > 0 {
                bytes[to..to + len].copy_from_slice(&file[from..from + len]);
            }
        };
        copy(0, 0, headers.headers_size);
        for section in &headers.sections {
            copy(section.raw_offset, section.address, section.raw_size);
        }
        Self::from_mapped(bytes)
    }

    /// From a copy of the image as it is mapped in memory.
    pub fn from_mapped(bytes: Vec<u8>) -> Result<Self, Error> {
        let headers = Headers::parse(&bytes).ok_or(Error::NotAnExe)?;
        let text = headers
            .sections
            .iter()
            .find(|s| &s.name == b".text\0\0\0")
            .map(|s| s.address..s.address.saturating_add(s.virtual_size).min(bytes.len()))
            .filter(|text| text.start < text.end)
            .ok_or(Error::NotAnExe)?;
        let mut functions: Vec<_> = bytes
            .get(headers.exceptions)
            .ok_or(Error::NotAnExe)?
            .as_chunks::<12>()
            .0
            .iter()
            .filter_map(|f| Some((u32_at(f, 0)?, u32_at(f, 4)?, u32_at(f, 8)?)))
            .filter(|&(begin, end, _)| {
                begin < end && text.contains(&(begin as usize)) && end as usize <= text.end
            })
            .collect();
        functions.sort_unstable();
        Ok(Self {
            bytes,
            text,
            functions,
        })
    }

    /// Where `needle` occurs in the code.
    pub fn find_code<'a>(&'a self, needle: &'a [u8]) -> impl Iterator<Item = u32> + 'a {
        memmem::find_iter(&self.bytes[self.text.clone()], needle)
            .map(|at| (at + self.text.start) as u32)
    }

    /// RVAs of every copy of the zero-terminated string `text`.
    pub fn find_string(&self, text: &str) -> Vec<u32> {
        let mut needle = vec![0];
        needle.extend_from_slice(text.as_bytes());
        needle.push(0);
        memmem::find_iter(&self.bytes, &needle)
            .map(|at| at as u32 + 1)
            .collect()
    }

    pub fn code(&self) -> &[u8] {
        &self.bytes[self.text.clone()]
    }

    pub fn code_start(&self) -> u32 {
        self.text.start as u32
    }

    /// Positions of every 32-bit displacement in the code that, if it ends
    /// its instruction, points at one of `targets`.
    pub fn displacements_to(&self, targets: &[u32]) -> Vec<u32> {
        let code = self.code();
        let base = self.code_start();
        code.windows(4)
            .enumerate()
            .filter_map(|(i, w)| {
                let at = base + i as u32;
                let disp = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
                targets
                    .contains(&at.wrapping_add(4).wrapping_add(disp))
                    .then_some(at)
            })
            .collect()
    }

    /// `lea r64, [rip + target]` for any of `targets`.
    pub fn loads_of_address(&self, targets: &[u32]) -> Vec<u32> {
        self.displacements_to(targets)
            .into_iter()
            .filter(|&at| {
                // REX.W 8D /r with a rip-relative operand.
                self.bytes
                    .get(at as usize - 3..at as usize)
                    .is_some_and(|b| b[0] & 0xfb == 0x48 && b[1] == 0x8d && b[2] & 0xc7 == 5)
            })
            .map(|at| at - 3)
            .collect()
    }

    /// Direct calls of the function at `target`.
    pub fn calls_of(&self, target: u32) -> Vec<u32> {
        self.displacements_to(&[target])
            .into_iter()
            .map(|at| at - 1)
            .filter(|&at| self.bytes[at as usize] == 0xe8)
            .collect()
    }

    fn part(&self, rva: u32) -> Option<(u32, u32, u32)> {
        let i = self.functions.partition_point(|f| f.0 <= rva);
        let part = *self.functions.get(i.checked_sub(1)?)?;
        (rva < part.1).then_some(part)
    }

    /// Begin and end of the function part (as listed in `.pdata`) at `rva`.
    pub fn function_part(&self, rva: u32) -> Option<Range<u32>> {
        self.part(rva).map(|f| f.0..f.1)
    }

    /// Start of the function containing `rva`. The compiler splits functions
    /// into parts; the unwind info of the later ones links to the first.
    pub fn function_start(&self, rva: u32) -> Option<u32> {
        const CHAINED: u8 = 4;
        let mut part = self.part(rva)?;
        for _ in 0..64 {
            let info = part.2 as usize;
            if self.bytes.get(info)? >> 3 & CHAINED == 0 {
                return Some(part.0);
            }
            let codes = usize::from(*self.bytes.get(info + 2)?);
            let parent = info + 4 + codes.next_multiple_of(2) * 2;
            part = (
                u32_at(&self.bytes, parent)?,
                u32_at(&self.bytes, parent + 4)?,
                u32_at(&self.bytes, parent + 8)?,
            );
        }
        None
    }

    /// Decodes from `start` to the end of the code or `end`.
    pub fn decode(&self, start: u32, end: Option<u32>) -> impl Iterator<Item = Instruction> + '_ {
        let from = (start as usize).clamp(self.text.start, self.text.end);
        let to = end.map_or(self.text.end, |e| (e as usize).clamp(from, self.text.end));
        Decoder::with_ip(64, &self.bytes[from..to], from as u64, DecoderOptions::NONE)
            .into_iter()
            .take_while(|i| !i.is_invalid())
    }

    /// The distinct function parts containing any of `positions`.
    pub fn parts_of(&self, positions: impl IntoIterator<Item = u32>) -> Vec<Range<u32>> {
        let parts: BTreeMap<u32, u32> = positions
            .into_iter()
            .filter_map(|at| self.part(at))
            .map(|f| (f.0, f.1))
            .collect();
        parts.into_iter().map(|(a, b)| a..b).collect()
    }
}
