//! The real `hoi4.exe` cannot be part of the repository, so these tests
//! assemble a small program with the same tell-tale code at freely chosen
//! offsets: the next version of the game, as it were.

use hoi4_offsets::{Error, Image, NAVAL_CATEGORIES, Offsets, YEAR_ZERO_HOURS, resolve};
use iced_x86::{
    BlockEncoder, BlockEncoderOptions, Code, Instruction, InstructionBlock, MemoryOperand,
    Register::{self, *},
};

const TEXT: u32 = 0x1000;
const RDATA: u32 = 0x2_0000;
const PDATA: u32 = 0x3_0000;
const IMAGE_SIZE: u32 = 0x4_0000;
const GAME_STATE: u32 = 0x3_8000;
const COUNTRY_DATABASE: u32 = 0x3_8100;

const DAILY: &str = "gamestate.daily";
const COUNTRIES: &str = "OutCountries[ i ]->GetCountryTag().GetIndex() == i";
const PRODUCTION: &str = "production.daily_serial";
const SPEED: &str = "vSpeed >= 0_fixed";

/// 1.20.2, as found in the real game (except for the addresses).
const V1_20_2: Offsets = Offsets {
    daily_update: 0,
    game_state: GAME_STATE,
    date: 0x468,
    countries: 0x310,
    tags: 0x358,
    production: 0xf68,
    equipment_lines: 0x58,
    building_lines: 0x70,
    speed: 0x30,
    speed_size: 8,
    equipment: 0x88,
    categories: 0x410,
};

fn at(base: Register, offset: u32) -> MemoryOperand {
    MemoryOperand::with_base_displ(base, i64::from(offset))
}

fn rip(target: u32) -> MemoryOperand {
    MemoryOperand::with_base_displ(RIP, i64::from(target))
}

fn load(to: Register, from: MemoryOperand) -> Instruction {
    let code = if to.is_gpr64() {
        Code::Mov_r64_rm64
    } else {
        Code::Mov_r32_rm32
    };
    Instruction::with2(code, to, from).unwrap()
}

fn lea(to: Register, from: MemoryOperand) -> Instruction {
    Instruction::with2(Code::Lea_r64_m, to, from).unwrap()
}

fn call(target: u32) -> Instruction {
    Instruction::with_branch(Code::Call_rel32_64, u64::from(target)).unwrap()
}

fn copy(to: Register, from: Register) -> Instruction {
    Instruction::with2(Code::Mov_r64_rm64, to, from).unwrap()
}

struct Program {
    code: Vec<u8>,
    functions: Vec<(u32, u32)>,
    strings: Vec<(&'static str, u32)>,
    rdata: Vec<u8>,
}

impl Program {
    fn new() -> Self {
        Self {
            code: Vec::new(),
            functions: Vec::new(),
            strings: Vec::new(),
            // Unwind info shared by all functions (version 1, no flags),
            // also the zero in front of the first string.
            rdata: vec![1, 0, 0, 0, 0, 0, 0, 0],
        }
    }

    fn string(&mut self, text: &'static str) -> MemoryOperand {
        let known = self.strings.iter().find(|s| s.0 == text).map(|s| s.1);
        rip(known.unwrap_or_else(|| {
            let rva = RDATA + self.rdata.len() as u32;
            self.rdata.extend_from_slice(text.as_bytes());
            self.rdata.push(0);
            self.strings.push((text, rva));
            rva
        }))
    }

    fn function(&mut self, body: &[Instruction]) -> u32 {
        let start = TEXT + self.code.len() as u32;
        let mut body = body.to_vec();
        body.push(Instruction::with(Code::Retnq));
        let block = InstructionBlock::new(&body, u64::from(start));
        let code = BlockEncoder::encode(64, block, BlockEncoderOptions::NONE)
            .unwrap()
            .code_buffer;
        self.code.extend_from_slice(&code);
        self.functions.push((start, TEXT + self.code.len() as u32));
        // Functions are padded with int3.
        self.code.resize(self.code.len().next_multiple_of(16), 0xcc);
        start
    }

    fn file(&self) -> Vec<u8> {
        let pdata: Vec<u8> = self
            .functions
            .iter()
            .flat_map(|&(start, end)| [start, end, RDATA])
            .flat_map(u32::to_le_bytes)
            .collect();
        let sections: [(&[u8; 8], u32, &[u8]); 3] = [
            (b".text\0\0\0", TEXT, &self.code),
            (b".rdata\0\0", RDATA, &self.rdata),
            (b".pdata\0\0", PDATA, &pdata),
        ];
        let mut file = vec![0; 0x400];
        let put = |file: &mut Vec<u8>, at: usize, bytes: &[u8]| {
            file[at..at + bytes.len()].copy_from_slice(bytes);
        };
        put(&mut file, 0, b"MZ");
        put(&mut file, 0x3c, &0x80u32.to_le_bytes());
        put(&mut file, 0x80, b"PE\0\0\x64\x86\x03\0");
        put(&mut file, 0x94, &240u16.to_le_bytes());
        let optional = 0x98;
        put(&mut file, optional + 56, &IMAGE_SIZE.to_le_bytes());
        put(&mut file, optional + 60, &0x400u32.to_le_bytes());
        put(&mut file, optional + 112 + 24, &PDATA.to_le_bytes());
        put(
            &mut file,
            optional + 112 + 28,
            &(pdata.len() as u32).to_le_bytes(),
        );
        for (i, (name, address, data)) in sections.into_iter().enumerate() {
            let header = optional + 240 + i * 40;
            let offset = file.len() as u32;
            let size = data.len() as u32;
            put(&mut file, header, name);
            put(&mut file, header + 8, &size.to_le_bytes());
            put(&mut file, header + 12, &address.to_le_bytes());
            put(&mut file, header + 16, &size.to_le_bytes());
            put(&mut file, header + 20, &offset.to_le_bytes());
            file.extend_from_slice(data);
        }
        file
    }
}

/// A program with everything the resolver looks for. `daily_update` is
/// filled in.
fn program(o: &mut Offsets) -> Program {
    let mut p = Program::new();
    for _ in 0..12 {
        p.function(&[
            load(RAX, rip(GAME_STATE)),
            load(ECX, at(RAX, o.date)),
            Instruction::with2(Code::Sub_rm32_imm32, ECX, YEAR_ZERO_HOURS).unwrap(),
        ]);
    }
    let text = p.string(DAILY);
    o.daily_update = p.function(&[lea(RDX, text)]);

    let text = p.string(COUNTRIES);
    let loader = p.function(&[lea(RCX, text)]);
    p.function(&[
        lea(R9, at(RCX, o.tags)),
        lea(R8, at(RCX, 0x340)),
        lea(RDX, at(RCX, o.countries)),
        load(RCX, rip(COUNTRY_DATABASE)),
        call(loader),
    ]);
    p.function(&[
        load(RCX, rip(GAME_STATE)),
        Instruction::with2(Code::Movsxd_r64_rm32, RAX, at(RBX, 0)).unwrap(),
        Instruction::with2(Code::Shl_rm64_imm8, RAX, 5).unwrap(),
        Instruction::with2(Code::Add_r64_rm64, RAX, at(RCX, o.tags)).unwrap(),
    ]);

    let text = p.string(PRODUCTION);
    p.function(&[
        copy(RBX, RCX),
        lea(R8, text),
        load(RCX, at(RBX, 0x2a8)),
        load(RDI, at(RBX, o.equipment_lines)),
        load(EAX, at(RBX, o.equipment_lines + 12)),
        load(EDI, at(RBX, o.building_lines + 12)),
        load(RDI, at(RBX, o.building_lines)),
    ]);
    for lines in [o.equipment_lines, o.equipment_lines, o.building_lines] {
        for _ in 0..6 {
            p.function(&[
                load(RAX, at(RSI, o.production)),
                load(RSI, at(RAX, lines)),
                load(EAX, at(RAX, lines + 12)),
            ]);
        }
    }

    let text = p.string(SPEED);
    let store = match o.speed_size {
        8 => Instruction::with2(Code::Mov_rm64_r64, at(RDI, o.speed), RBX),
        _ => Instruction::with2(Code::Mov_rm32_r32, at(RDI, o.speed), EBX),
    };
    p.function(&[lea(RCX, text), store.unwrap()]);

    let getter = p.function(&[load(RAX, at(RCX, 0x5a8))]);
    let mask = Instruction::with2(Code::Mov_r64_imm64, RDX, NAVAL_CATEGORIES).unwrap();
    for _ in 0..12 {
        p.function(&[
            load(RDX, at(R14, o.equipment)),
            load(RCX, at(RDX, o.categories - 0x18)),
            call(getter),
            mask,
            Instruction::with2(Code::Test_rm64_r64, RDX, RAX).unwrap(),
        ]);
    }
    for _ in 0..6 {
        p.function(&[
            load(RAX, at(R14, o.equipment)),
            load(RAX, at(RAX, o.categories)),
            mask,
            Instruction::with2(Code::Test_rm64_r64, RDX, RAX).unwrap(),
        ]);
    }
    p
}

fn run(p: &Program) -> Result<Offsets, Error> {
    resolve(&Image::from_file(&p.file()).unwrap())
}

#[test]
fn finds_the_known_layout() {
    let mut expected = V1_20_2;
    let p = program(&mut expected);
    assert_eq!(run(&p), Ok(expected));
}

#[test]
fn follows_every_offset_that_moves() {
    let changes: [fn(&mut Offsets); 9] = [
        |o| o.date = 0x4a8,
        |o| o.countries = 0x2f0,
        |o| o.tags = 0x3a0,
        |o| o.production = 0xf78,
        |o| {
            o.equipment_lines = 0x68;
            o.building_lines = 0x80;
        },
        |o| o.speed = 0x2c,
        |o| o.speed_size = 4,
        |o| o.equipment = 0x98,
        |o| o.categories = 0x3f8,
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut expected = V1_20_2;
        change(&mut expected);
        let p = program(&mut expected);
        assert_eq!(run(&p), Ok(expected), "change {i}");
    }
}

/// Each text is an anchor; without it there must be an error, not a guess.
#[test]
fn refuses_when_an_anchor_is_gone() {
    for text in [DAILY, COUNTRIES, PRODUCTION, SPEED] {
        let mut p = program(&mut V1_20_2.clone());
        let at = p.strings.iter().find(|s| s.0 == text).unwrap().1 - RDATA;
        p.rdata[at as usize] = b'?';
        let result = run(&p);
        assert!(
            matches!(result, Err(Error::NotFound { .. })),
            "{text}: {result:?}"
        );
    }
}

#[test]
fn refuses_when_an_anchor_is_ambiguous() {
    let mut p = program(&mut V1_20_2.clone());
    let text = p.string(DAILY);
    p.function(&[lea(RDX, text)]);
    assert!(run(&p).is_err(), "two daily updates");

    let mut p = program(&mut V1_20_2.clone());
    for _ in 0..8 {
        p.function(&[
            load(RAX, at(RSI, 0x1220)),
            load(RSI, at(RAX, V1_20_2.equipment_lines)),
            load(EAX, at(RAX, V1_20_2.equipment_lines + 12)),
        ]);
    }
    let err = run(&p).unwrap_err().to_string();
    assert!(err.contains("a country's production"), "{err}");

    let mut p = program(&mut V1_20_2.clone());
    let text = p.string(SPEED);
    p.function(&[
        lea(RCX, text),
        Instruction::with2(Code::Mov_rm64_r64, at(RDI, 0x38), RBX).unwrap(),
    ]);
    let err = run(&p).unwrap_err().to_string();
    assert!(err.contains("output of a production line"), "{err}");
}

#[test]
fn other_files_are_errors() {
    for file in [&b""[..], b"MZ", b"not a program", &[0; 0x1000]] {
        assert!(matches!(Image::from_file(file), Err(Error::NotAnExe)));
    }
    // Truncated or damaged programs must not panic.
    let file = program(&mut V1_20_2.clone()).file();
    for len in (0..file.len()).step_by(97) {
        let _ = Image::from_file(&file[..len]).map(|image| resolve(&image));
    }
    for at in 0x3c..0x210 {
        let mut damaged = file.clone();
        damaged[at] ^= 0xff;
        let _ = Image::from_file(&damaged).map(|image| resolve(&image));
    }
}
