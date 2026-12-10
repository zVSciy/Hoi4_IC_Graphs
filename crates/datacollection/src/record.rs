//! Turns the game state into the lines of the output file.
//!
//! The format is read by the app's `data::parser` and by files people already
//! have, so it must not change: one line per country, kind and day,
//!
//! ```text
//!  1:00, 28 Feb, 1936 GER MIL 1 56.545500
//! ```
//!
//! (with five empty fields at the end, i.e. trailing spaces).

use std::fmt::Write;

use hoi4_offsets::{ARRAY_COUNT, NAVAL_CATEGORIES, Offsets, YEAR_ZERO_HOURS};

use crate::memory::{read, read_many};

/// The game stores fractions as integers with 5 decimals.
const FIXED_POINT: f64 = 100_000.0;
/// More than any game or mod has; larger counts mean the layout is wrong.
const MAX_COUNTRIES: usize = 10_000;
const MAX_LINES: usize = 10_000;

/// A game date as the game prints it, but always in English: the app does not
/// know the month names of other languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    year: i32,
    /// 0-based.
    month: usize,
    day: i32,
    /// 1 to 24.
    hour: i32,
}

impl Date {
    pub fn from_hours(hours: i32) -> Option<Self> {
        const MONTHS: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let hours = hours.checked_sub(YEAR_ZERO_HOURS).filter(|h| *h >= 0)?;
        let year = hours / (365 * 24);
        // The app reads years with four digits; anything else is no date.
        if !(1000..=9999).contains(&year) {
            return None;
        }
        let mut day = hours / 24 % 365;
        let mut month = 0;
        while day >= MONTHS[month] {
            day -= MONTHS[month];
            month += 1;
        }
        Some(Self {
            year,
            month,
            day: day + 1,
            hour: hours % 24 + 1,
        })
    }

    /// The game also updates at noon of the first day, which is not a full
    /// day and has never been recorded.
    pub fn is_noon(self) -> bool {
        self.hour == 12
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const NAMES: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        write!(
            f,
            " {}:00, {} {}, {}",
            self.hour, self.day, NAMES[self.month], self.year
        )
    }
}

/// IC per day of one country.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Production {
    military: i64,
    naval: i64,
    civilian: i64,
}

/// The elements of the array of pointers at `address`.
fn pointers(address: usize, max: usize) -> Option<Vec<u64>> {
    let count = usize::try_from(read::<i32>(address + ARRAY_COUNT as usize)?).ok()?;
    match count {
        0 => Some(Vec::new()),
        _ if count > max => None,
        _ => read_many(read::<u64>(address)? as usize, count),
    }
}

fn speed(line: usize, offsets: &Offsets) -> Option<i64> {
    let address = line + offsets.speed as usize;
    match offsets.speed_size {
        8 => read::<i64>(address),
        _ => read::<i32>(address).map(i64::from),
    }
}

/// `Ok(None)` for a country that makes no equipment, `Err` if its memory does
/// not look as expected.
fn production(country: usize, offsets: &Offsets) -> Result<Option<Production>, ()> {
    let status = read::<u64>(country + offsets.production as usize).ok_or(())? as usize;
    if status == 0 {
        return Ok(None);
    }
    let equipment = pointers(status + offsets.equipment_lines as usize, MAX_LINES).ok_or(())?;
    if equipment.is_empty() {
        return Ok(None);
    }
    let buildings = pointers(status + offsets.building_lines as usize, MAX_LINES).ok_or(())?;
    let mut sum = Production::default();
    for line in equipment.into_iter().filter(|&line| line != 0) {
        let line = line as usize;
        let speed = speed(line, offsets).ok_or(())?;
        let made = read::<u64>(line + offsets.equipment as usize).ok_or(())? as usize;
        let naval = made != 0
            && read::<u64>(made + offsets.categories as usize).ok_or(())? & NAVAL_CATEGORIES != 0;
        let kind = if naval {
            &mut sum.naval
        } else {
            &mut sum.military
        };
        *kind = kind.checked_add(speed).ok_or(())?;
    }
    for line in buildings.into_iter().filter(|&line| line != 0) {
        let speed = speed(line as usize, offsets).ok_or(())?;
        sum.civilian = sum.civilian.checked_add(speed).ok_or(())?;
    }
    // No country makes 10 million IC a day, and none makes less than nothing.
    let plausible = 0..(10_000_000 * FIXED_POINT as i64);
    if [sum.military, sum.naval, sum.civilian]
        .iter()
        .all(|value| plausible.contains(value))
    {
        Ok(Some(sum))
    } else {
        Err(())
    }
}

/// A three-character tag in an MSVC `std::string`. Short strings are stored
/// in place, followed by their length and capacity.
fn tag(string: usize) -> Option<String> {
    let bytes = read::<[u8; 16]>(string)?;
    let len = read::<u64>(string + 16)?;
    let tag = bytes.get(..3)?;
    (len == 3
        && tag
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
    .then(|| String::from_utf8_lossy(tag).into_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Day {
    /// Nothing to record at this time.
    Skip,
    Lines {
        text: String,
        date: Date,
        countries: usize,
        /// Countries whose memory did not look as expected.
        unreadable: usize,
    },
}

/// The lines for the current day, or why there are none.
pub fn record(game_state: usize, offsets: &Offsets) -> Result<Day, String> {
    let hours = read::<i32>(game_state + offsets.date as usize).ok_or("the date is unreadable")?;
    let date = Date::from_hours(hours).ok_or_else(|| format!("{hours} is not a date"))?;
    if date.is_noon() {
        return Ok(Day::Skip);
    }
    let countries = pointers(game_state + offsets.countries as usize, MAX_COUNTRIES)
        .ok_or("the country list is unreadable")?;
    let tags = read::<u64>(game_state + offsets.tags as usize).ok_or("no country tags")? as usize;

    let mut text = String::new();
    let (mut recorded, mut unreadable) = (0, 0);
    // Country 0 is the placeholder "---".
    for (index, &country) in countries.iter().enumerate().skip(1) {
        if country == 0 {
            continue;
        }
        let sum = match production(country as usize, offsets) {
            Ok(Some(sum)) => sum,
            Ok(None) => continue,
            Err(()) => {
                unreadable += 1;
                continue;
            }
        };
        let Some(tag) = tag(tags + index * 32) else {
            unreadable += 1;
            continue;
        };
        for (kind, value) in [
            ("MIL", sum.military),
            ("NAV", sum.naval),
            ("CIV", sum.civilian),
        ] {
            let value = value as f64 / FIXED_POINT;
            let _ = write!(text, "{date} {tag} {kind} 1 {value:.6}     \r\n");
        }
        recorded += 1;
    }
    if recorded == 0 && unreadable > 0 {
        return Err(format!("none of {unreadable} countries could be read"));
    }
    Ok(Day::Lines {
        text,
        date,
        countries: recorded,
        unreadable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFSETS: Offsets = Offsets {
        daily_update: 0,
        game_state: 0,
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

    fn hours(year: i32, day_of_year: i32, hour: i32) -> i32 {
        YEAR_ZERO_HOURS + (year * 365 + day_of_year) * 24 + hour
    }

    /// A piece of fake game memory.
    struct Object(Vec<u64>);

    impl Object {
        fn new(size: u32) -> Self {
            Self(vec![0; size as usize / 8 + 8])
        }
        fn address(&self) -> u64 {
            self.0.as_ptr() as u64
        }
        fn set(&mut self, offset: u32, value: u64) {
            self.0[offset as usize / 8] = value;
        }
        fn set_array(&mut self, offset: u32, items: &[u64]) {
            self.set(offset, items.as_ptr() as u64);
            // The count is the upper half of the second u64.
            self.set(offset + 8, (items.len() as u64) << 32);
        }
    }

    /// A game state with the countries ---, GER (2 tank lines, 1 ship line,
    /// 1 building line) and SWI (makes nothing).
    struct Game {
        state: Object,
        _objects: Vec<Object>,
        _arrays: Vec<Vec<u64>>,
    }

    fn game(hours: i32) -> Game {
        let mut tank = Object::new(OFFSETS.categories);
        tank.set(OFFSETS.categories, 1 << 13);
        let mut ship = Object::new(OFFSETS.categories);
        ship.set(OFFSETS.categories, 1 << 7);
        let line = |speed: u64, made: u64| {
            let mut line = Object::new(OFFSETS.equipment);
            line.set(OFFSETS.speed, speed);
            line.set(OFFSETS.equipment, made);
            line
        };
        let lines = [
            line(1_250_000, tank.address()),
            line(50_000, tank.address()),
            line(1_530_000, ship.address()),
            line(2_760_000, 0),
        ];
        let address: Vec<u64> = lines.iter().map(Object::address).collect();
        let (equipment, buildings) = (address[..3].to_vec(), address[3..].to_vec());
        let mut production = Object::new(0x100);
        production.set_array(OFFSETS.equipment_lines, &equipment);
        production.set_array(OFFSETS.building_lines, &buildings);
        let idle = Object::new(0x100);
        let mut germany = Object::new(OFFSETS.production);
        germany.set(OFFSETS.production, production.address());
        let mut switzerland = Object::new(OFFSETS.production);
        switzerland.set(OFFSETS.production, idle.address());

        let countries = vec![0, germany.address(), switzerland.address()];
        let mut tags = Vec::new();
        for tag in ["---", "GER", "SWI"] {
            let mut text = [0; 8];
            text[..3].copy_from_slice(tag.as_bytes());
            tags.extend([u64::from_le_bytes(text), 0, 3, 15]);
        }
        let mut state = Object::new(OFFSETS.date);
        state.set(OFFSETS.date, hours as u64);
        state.set_array(OFFSETS.countries, &countries);
        state.set(OFFSETS.tags, tags.as_ptr() as u64);
        let mut objects = vec![tank, ship, production, idle, germany, switzerland];
        objects.extend(lines);
        Game {
            state,
            _objects: objects,
            _arrays: vec![equipment, buildings, countries, tags],
        }
    }

    #[test]
    fn writes_the_lines_the_app_reads() {
        let game = game(hours(1936, 58, 0));
        let day = record(game.state.address() as usize, &OFFSETS).unwrap();
        let Day::Lines {
            text,
            countries,
            unreadable,
            ..
        } = day
        else {
            panic!("{day:?}");
        };
        assert_eq!(
            text,
            " 1:00, 28 Feb, 1936 GER MIL 1 13.000000     \r\n \
             1:00, 28 Feb, 1936 GER NAV 1 15.300000     \r\n \
             1:00, 28 Feb, 1936 GER CIV 1 27.600000     \r\n"
        );
        assert_eq!((countries, unreadable), (1, 0));
    }

    #[test]
    fn skips_the_first_noon() {
        let game = game(hours(1936, 0, 11));
        assert_eq!(
            record(game.state.address() as usize, &OFFSETS),
            Ok(Day::Skip)
        );
    }

    #[test]
    fn wrong_layouts_are_errors_not_crashes() {
        assert!(record(0, &OFFSETS).is_err());
        assert!(record(0xdead_beef, &OFFSETS).is_err());
        let game = game(hours(1936, 58, 0));
        let state = game.state.address() as usize;
        for wrong in [
            Offsets {
                date: 0x310,
                ..OFFSETS
            },
            // The speed field read from a pointer.
            Offsets {
                speed: OFFSETS.equipment,
                ..OFFSETS
            },
            Offsets {
                countries: OFFSETS.tags,
                ..OFFSETS
            },
        ] {
            let result = record(state, &wrong);
            assert!(
                !matches!(&result, Ok(Day::Lines { text, .. }) if !text.is_empty()),
                "{result:?}"
            );
        }
    }

    #[test]
    fn formats_dates_like_the_game() {
        let date = |y, d, h| Date::from_hours(hours(y, d, h)).unwrap().to_string();
        assert_eq!(date(1936, 0, 0), " 1:00, 1 Jan, 1936");
        assert_eq!(date(1936, 0, 11), " 12:00, 1 Jan, 1936");
        assert_eq!(date(1936, 59, 0), " 1:00, 1 Mar, 1936", "no leap days");
        assert_eq!(date(1945, 364, 23), " 24:00, 31 Dec, 1945");
        // 1936.1.1.12, the start of the game, as stored in save games.
        assert_eq!(hours(1936, 0, 11), 60_759_371);
        for wrong in [0, -1, i32::MAX, i32::MIN, YEAR_ZERO_HOURS] {
            assert_eq!(Date::from_hours(wrong), None, "{wrong}");
        }
    }
}
