//! Deriving every [`Offsets`] field from the game's code.

use std::{collections::BTreeMap, fmt::Debug};

use iced_x86::{
    FlowControl, Instruction, InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register,
};

use crate::{ARRAY_COUNT, Error, Image, NAVAL_CATEGORIES, Offsets, YEAR_ZERO_HOURS};

type Result<T> = std::result::Result<T, Error>;

pub fn resolve(image: &Image) -> Result<Offsets> {
    let daily_update = function_naming(image, "gamestate.daily", "the daily update")?;
    let (game_state, date) = game_state_and_date(image)?;
    let (countries, tags) = country_arrays(image, game_state)?;
    let (equipment_lines, building_lines) = line_arrays(image)?;
    let production = production(image, equipment_lines, building_lines)?;
    let (speed, speed_size) = speed(image)?;
    let (equipment, categories) = equipment(image)?;
    Ok(Offsets {
        daily_update,
        game_state,
        date,
        countries,
        tags,
        production,
        equipment_lines,
        building_lines,
        speed,
        speed_size,
        equipment,
        categories,
    })
}

fn not_found(what: &'static str, detail: impl Into<String>) -> Error {
    Error::NotFound {
        what,
        detail: detail.into(),
    }
}

/// Counts how many places in the code agree on a value.
struct Votes<T>(BTreeMap<T, usize>);

impl<T: Ord + Copy + Debug> Votes<T> {
    fn new() -> Self {
        Self(BTreeMap::new())
    }

    fn add(&mut self, value: T) {
        *self.0.entry(value).or_default() += 1;
    }

    /// The value with at least `min` votes and three times as many as any other.
    fn winner(&self, what: &'static str, min: usize) -> Result<T> {
        let mut ranked: Vec<_> = self.0.iter().map(|(v, n)| (*n, *v)).collect();
        ranked.sort_unstable_by(|a, b| b.cmp(a));
        let second = ranked.get(1).map_or(0, |r| r.0);
        match ranked.first() {
            Some(&(first, value)) if first >= min && first >= second * 3 => Ok(value),
            _ => {
                ranked.truncate(3);
                Err(not_found(
                    what,
                    format!("no clear result, votes: {ranked:x?}"),
                ))
            }
        }
    }
}

/// `[base + offset]` without an index: the 64-bit base register and the offset.
fn field(i: &Instruction) -> Option<(Register, u32)> {
    let plain = (0..i.op_count()).any(|op| i.op_kind(op) == OpKind::Memory)
        && i.memory_index() == Register::None
        && i.memory_base().is_gpr64();
    let offset = u32::try_from(i.memory_displacement64()).ok()?;
    plain.then_some((i.memory_base(), offset))
}

/// `mov r64, [base + offset]`: (target, base, offset).
fn load_pointer(i: &Instruction) -> Option<(Register, Register, u32)> {
    if i.mnemonic() != Mnemonic::Mov || !i.op0_register().is_gpr64() {
        return None;
    }
    let (base, offset) = field(i)?;
    Some((i.op0_register(), base, offset))
}

/// `mov r64, [rip + global]`: (target, global).
fn load_global(i: &Instruction) -> Option<(Register, u32)> {
    (i.mnemonic() == Mnemonic::Mov && i.op0_register().is_gpr64() && i.is_ip_rel_memory_operand())
        .then(|| {
            Some((
                i.op0_register(),
                u32::try_from(i.ip_rel_memory_address()).ok()?,
            ))
        })
        .flatten()
}

fn leaves(i: &Instruction) -> bool {
    matches!(
        i.flow_control(),
        FlowControl::Return
            | FlowControl::UnconditionalBranch
            | FlowControl::IndirectBranch
            | FlowControl::Interrupt
    )
}

/// Tells which registers an instruction changes.
struct Writes(InstructionInfoFactory);

impl Writes {
    fn new() -> Self {
        Self(InstructionInfoFactory::new())
    }

    fn to(&mut self, i: &Instruction, register: Register) -> bool {
        if i.flow_control() == FlowControl::Call || i.flow_control() == FlowControl::IndirectCall {
            use Register::*;
            return matches!(register, RAX | RCX | RDX | R8 | R9 | R10 | R11);
        }
        self.0.info(i).used_registers().iter().any(|used| {
            used.register().full_register() == register
                && matches!(
                    used.access(),
                    OpAccess::Write
                        | OpAccess::CondWrite
                        | OpAccess::ReadWrite
                        | OpAccess::ReadCondWrite
                )
        })
    }
}

/// The only function that uses the string `text`.
fn function_naming(image: &Image, text: &str, what: &'static str) -> Result<u32> {
    let uses = image.loads_of_address(&image.find_string(text));
    let mut functions: Vec<u32> = uses
        .iter()
        .filter_map(|&at| image.function_start(at))
        .collect();
    functions.sort_unstable();
    functions.dedup();
    match functions[..] {
        [function] => Ok(function),
        _ => Err(not_found(
            what,
            format!("{} functions contain {text:?}", functions.len()),
        )),
    }
}

/// Every `mov r64, [rip + global]` in the code, as (address, global).
fn global_loads(image: &Image) -> impl Iterator<Item = u32> + '_ {
    let start = image.code_start();
    image
        .code()
        .windows(3)
        .enumerate()
        .filter(|(_, b)| b[0] & 0xfb == 0x48 && b[1] == 0x8b && b[2] & 0xc7 == 5)
        .map(move |(i, _)| start + i as u32)
}

/// All date arithmetic on the current date looks like
/// `gamestate->date - YEAR_ZERO_HOURS`, which gives both at once.
fn game_state_and_date(image: &Image) -> Result<(u32, u32)> {
    let mut writes = Writes::new();
    let mut votes = Votes::new();
    for at in global_loads(image) {
        let mut code = image.decode(at, None);
        let Some((pointer, global)) = code.next().as_ref().and_then(load_global) else {
            continue;
        };
        let mut date: Option<(Register, u32)> = None;
        for i in code.take(8) {
            if let Some((register, offset)) = date {
                let subtracts = match i.mnemonic() {
                    Mnemonic::Sub => {
                        i.op0_register() == register
                            && i.op1_kind() == OpKind::Immediate32
                            && i.immediate32() == YEAR_ZERO_HOURS as u32
                    }
                    Mnemonic::Lea => {
                        i.memory_base().full_register() == register.full_register()
                            && i.memory_displacement64() as u32 == (-YEAR_ZERO_HOURS) as u32
                    }
                    _ => false,
                };
                if subtracts {
                    votes.add((global, offset));
                    break;
                }
                if writes.to(&i, register.full_register()) {
                    date = None;
                }
            }
            if i.mnemonic() == Mnemonic::Mov
                && i.op0_register().is_gpr32()
                && let Some((base, offset)) = field(&i)
                && base == pointer
            {
                date = Some((i.op0_register(), offset));
            }
            if leaves(&i) || (date.is_none() && writes.to(&i, pointer)) {
                break;
            }
        }
    }
    votes.winner("the game state and its date", 10)
}

/// The country list is filled by a function that asserts that a country's
/// index is its position. Its only caller passes it the game state's arrays.
/// The tag array is confirmed by the game's own lookup of a tag by index.
fn country_arrays(image: &Image, game_state: u32) -> Result<(u32, u32)> {
    const WHAT: &str = "the country list";
    let loader = function_naming(
        image,
        "OutCountries[ i ]->GetCountryTag().GetIndex() == i",
        WHAT,
    )?;
    let mut writes = Writes::new();
    let mut votes = Votes::new();
    for call in image.calls_of(loader) {
        let Some(part) = image.function_part(call) else {
            continue;
        };
        // Arguments 2 (countries) and 4 (tags): lea rdx/r9, [gamestate + offset]
        let mut countries = None;
        let mut tags = None;
        for i in image.decode(part.start, Some(call)) {
            for (register, value) in [(Register::RDX, &mut countries), (Register::R9, &mut tags)] {
                if i.mnemonic() == Mnemonic::Lea && i.op0_register() == register {
                    *value = field(&i);
                } else if writes.to(&i, register) {
                    *value = None;
                }
            }
        }
        if let (Some((base, countries)), Some((other, tags))) = (countries, tags)
            && base == other
        {
            votes.add((countries, tags));
        }
    }
    let (countries, tags) = votes.winner(WHAT, 1)?;

    // mov a, [game_state]; ...; shl index, 5; add index, [a + tags]
    let confirmed = global_loads(image).any(|at| {
        let mut code = image.decode(at, None);
        let Some((pointer, global)) = code.next().as_ref().and_then(load_global) else {
            return false;
        };
        if global != game_state {
            return false;
        }
        let mut scaled = Register::None;
        for i in code.take(5) {
            if i.mnemonic() == Mnemonic::Shl && i.op1_kind() == OpKind::Immediate8 {
                // 32 bytes, the size of a std::string.
                scaled = if i.immediate8() == 5 {
                    i.op0_register()
                } else {
                    Register::None
                };
            } else if i.mnemonic() == Mnemonic::Add
                && i.op0_register() == scaled
                && field(&i) == Some((pointer, tags))
            {
                return true;
            }
        }
        false
    });
    if confirmed {
        Ok((countries, tags))
    } else {
        Err(not_found(
            "the country tags",
            format!("no tag lookup uses offset {tags:#x}"),
        ))
    }
}

/// The daily production update goes through the equipment lines first and the
/// building lines second. Each array is used as pointer and count.
fn line_arrays(image: &Image) -> Result<(u32, u32)> {
    const WHAT: &str = "the production lines";
    let start = function_naming(image, "production.daily_serial", WHAT)?;
    let end = image.function_part(start).map(|part| part.end);
    let mut writes = Writes::new();
    let mut this = vec![Register::RCX];
    let (mut pointers, mut counts) = (Vec::new(), Vec::new());
    let mut arrays: Vec<u32> = Vec::new();
    for i in image.decode(start, end) {
        if let Some((base, offset)) = field(&i)
            && this.contains(&base)
        {
            match i.memory_size().size() {
                8 if i.mnemonic() == Mnemonic::Mov => pointers.push(offset),
                4 => counts.push(offset),
                _ => {}
            }
            for &pointer in &pointers {
                if counts.contains(&(pointer + ARRAY_COUNT)) && !arrays.contains(&pointer) {
                    arrays.push(pointer);
                }
            }
        }
        let copied = i.mnemonic() == Mnemonic::Mov
            && i.op0_register().is_gpr64()
            && i.op1_kind() == OpKind::Register
            && this.contains(&i.op1_register());
        this.retain(|&register| !writes.to(&i, register));
        if copied {
            this.push(i.op0_register());
        }
    }
    match arrays[..] {
        // Two neighbouring 24-byte arrays.
        [equipment, building, ..] if building == equipment + 24 => Ok((equipment, building)),
        _ => Err(not_found(WHAT, format!("arrays at {arrays:x?}"))),
    }
}

/// Whatever is loaded from a country and then used as pointer and count of the
/// equipment lines. The building lines must agree.
fn production(image: &Image, equipment_lines: u32, building_lines: u32) -> Result<u32> {
    const WHAT: &str = "a country's production";
    let mut writes = Writes::new();
    let mut equipment = Votes::new();
    let mut building = Votes::new();
    let start = image.code_start();
    for (at, b) in image.code().windows(7).enumerate() {
        // REX.W mov r64, [r64 + disp32], at an offset that can be a large object's.
        if b[0] & 0xf8 != 0x48 || b[1] != 0x8b || b[2] & 0xc0 != 0x80 || b[2] & 7 == 4 {
            continue;
        }
        let offset = u32::from_le_bytes([b[3], b[4], b[5], b[6]]);
        if !(0x400..0x4000).contains(&offset) {
            continue;
        }
        let mut code = image.decode(start + at as u32, None);
        let Some((target, _, offset)) = code.next().as_ref().and_then(load_pointer) else {
            continue;
        };
        let mut used = Vec::new();
        for i in code.take(9) {
            if let Some((base, offset)) = field(&i)
                && base == target
            {
                used.push(offset);
            }
            if leaves(&i) || writes.to(&i, target) {
                break;
            }
        }
        for (lines, votes) in [
            (equipment_lines, &mut equipment),
            (building_lines, &mut building),
        ] {
            if used.contains(&lines) && used.contains(&(lines + ARRAY_COUNT)) {
                votes.add(offset);
            }
        }
    }
    let production = equipment.winner(WHAT, 10)?;
    let most = building.0.iter().max_by_key(|(_, votes)| **votes);
    match most {
        Some((&offset, &votes)) if offset == production && votes >= 5 => Ok(production),
        _ => Err(not_found(
            WHAT,
            format!("equipment lines say {production:#x}, building lines {most:x?}"),
        )),
    }
}

/// The setter of a line's speed asserts that it is not negative and then
/// stores it, also where it is inlined. Every use must agree.
fn speed(image: &Image) -> Result<(u32, u32)> {
    const WHAT: &str = "the output of a production line";
    let uses = image.loads_of_address(&image.find_string("vSpeed >= 0_fixed"));
    let mut stores: Vec<Option<(u32, u32)>> = uses
        .iter()
        .map(|&at| {
            image.decode(at, None).take(12).find_map(|i| {
                let stores = i.mnemonic() == Mnemonic::Mov
                    && i.op0_kind() == OpKind::Memory
                    && i.op1_kind() == OpKind::Register
                    && i.memory_base() != Register::RSP
                    && i.memory_size().size() >= 4;
                let (_, offset) = field(&i).filter(|_| stores)?;
                Some((offset, i.memory_size().size() as u32))
            })
        })
        .collect();
    stores.sort_unstable();
    stores.dedup();
    match stores[..] {
        [Some(store)] => Ok(store),
        _ => Err(not_found(WHAT, format!("stores: {stores:x?}"))),
    }
}

/// Follows the checks for ships. `GetCategories(equipment->type)` is called
/// right before many of them, which gives the type's offset; the equipment
/// also keeps a copy of its categories next to the type, which is checked
/// directly in others.
fn equipment(image: &Image) -> Result<(u32, u32)> {
    const WHAT: &str = "the equipment categories";
    let mut writes = Writes::new();
    let mask = NAVAL_CATEGORIES.to_le_bytes();
    let checks = image.find_code(&mask);

    let mut getters = Votes::new();
    let mut flags = Votes::new();
    for part in image.parts_of(checks) {
        let code: Vec<Instruction> = image.decode(part.start, Some(part.end)).collect();
        for (n, i) in code.iter().enumerate() {
            // call getter; (moves); mov r64, mask
            if i.mnemonic() == Mnemonic::Mov
                && i.op1_kind() == OpKind::Immediate64
                && i.immediate64() == NAVAL_CATEGORIES
                && let Some(call) = code[n.saturating_sub(3)..n]
                    .iter()
                    .rev()
                    .find(|i| i.is_call_near())
            {
                getters.add(call.near_branch_target() as u32);
            }
            if !matches!(i.mnemonic(), Mnemonic::Test | Mnemonic::And) {
                continue;
            }
            // test r64, [equipment + offset], or a register loaded from there
            if i.memory_size().size() == 8
                && let Some((_, offset)) = field(i)
            {
                flags.add(offset);
                continue;
            }
            for operand in [i.op0_register(), i.op1_register()] {
                let source = code[n.saturating_sub(12)..n]
                    .iter()
                    .rev()
                    .find(|i| operand.is_gpr64() && writes.to(i, operand));
                if let Some((_, _, offset)) = source.and_then(load_pointer) {
                    flags.add(offset);
                }
            }
        }
    }

    let getter = getters.winner("the equipment category lookup", 5)?;
    let mut types = Votes::new();
    for call in image.calls_of(getter) {
        // mov rcx, [equipment + type] is 7 bytes long for any large offset.
        if let Some(i) = image.decode(call - 7, Some(call)).next()
            && i.next_ip() == u64::from(call)
            && let Some((Register::RCX, _, offset)) = load_pointer(&i)
        {
            types.add(offset);
        }
    }
    let equipment_type = types.winner("the equipment type", 10)?;

    let mut near = Votes(flags.0.clone());
    near.0
        .retain(|&offset, _| offset > equipment_type && offset <= equipment_type + 0x40);
    let categories = near.winner(WHAT, 5)?;

    // mov a, [line + equipment]; ...; mov b, [a + type]
    let start = image.code_start();
    let mut lines = Votes::new();
    let mut direct = Votes::new();
    for (at, b) in image.code().windows(3).enumerate() {
        if b[0] & 0xf8 != 0x48 || b[1] != 0x8b || !matches!(b[2] & 0xc0, 0x40 | 0x80) {
            continue;
        }
        let mut code = image.decode(start + at as u32, None);
        let Some((target, base, offset)) = code.next().as_ref().and_then(load_pointer) else {
            continue;
        };
        if matches!(base, Register::RSP | Register::RBP) {
            continue;
        }
        for i in code.take(2) {
            if let Some((used, inner)) = field(&i)
                && used == target
            {
                if inner == equipment_type {
                    lines.add(offset);
                } else if inner == categories {
                    direct.add(offset);
                }
                break;
            }
            if leaves(&i) || writes.to(&i, target) {
                break;
            }
        }
    }
    let line = lines.winner("a production line's equipment", 10)?;
    if direct.0.get(&line).is_none_or(|&votes| votes < 2) {
        return Err(not_found(
            WHAT,
            format!("line {line:#x} and categories {categories:#x} are never used together"),
        ));
    }
    Ok((line, categories))
}
