//! Deliberately small allocation-free reader for the public config.json subset.
//! Unsupported fields are errors. No ignored gameplay options, implicit values
//! for a missing condition operand, duplicate fields or partial rule updates.
use super::*;
type Result<T> = core::result::Result<T, Error>;

pub fn parse(
    data: &[u8],
    rule: &mut Rule,
    resolve: &mut impl FnMut(&[u8], u32) -> Option<u32>,
) -> core::result::Result<(), (Error, usize)> {
    if data.is_empty() || data.len() > MAX_CONFIG {
        return Err((Error::Limit, 0));
    }
    let mut reader = Reader {
        data,
        pos: if data.starts_with(b"\xef\xbb\xbf") {
            3
        } else {
            0
        },
    };
    reader
        .top(rule, resolve)
        .map_err(|error| (error, reader.pos))
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

fn once(mask: &mut u32, bit: u32) -> Result<()> {
    if *mask & bit != 0 {
        return Err(Error::Duplicate);
    }
    *mask |= bit;
    Ok(())
}

impl<'a> Reader<'a> {
    fn byte(&self) -> u8 {
        self.data.get(self.pos).copied().unwrap_or(0)
    }
    fn skip(&mut self) {
        while matches!(self.byte(), b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }
    fn eat(&mut self, expected: u8) -> bool {
        self.skip();
        if self.byte() != expected {
            return false;
        }
        self.pos += 1;
        true
    }
    fn need(&mut self, expected: u8) -> Result<()> {
        if self.eat(expected) {
            Ok(())
        } else {
            Err(Error::Invalid)
        }
    }
    fn consume(&mut self, token: &[u8]) -> bool {
        self.skip();
        let end = self.pos + token.len();
        if self.data.get(self.pos..end) != Some(token) {
            return false;
        }
        self.pos = end;
        true
    }
    fn boolean(&mut self) -> Result<bool> {
        if self.consume(b"true") {
            Ok(true)
        } else if self.consume(b"false") {
            Ok(false)
        } else {
            Err(Error::Invalid)
        }
    }
    fn string(&mut self, display: bool) -> Result<&'a [u8]> {
        self.need(b'"')?;
        let start = self.pos;
        loop {
            match self.byte() {
                b'"' => {
                    let out = self.data.get(start..self.pos).ok_or(Error::Invalid)?;
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' if display => {
                    self.pos += 1;
                    match self.byte() {
                        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => (),
                        b'u' => {
                            for _ in 0..4 {
                                self.pos += 1;
                                if !self.byte().is_ascii_hexdigit() {
                                    return Err(Error::Invalid);
                                }
                            }
                        }
                        _ => return Err(Error::Invalid),
                    }
                }
                b'\\' | 0..=0x1f | 0x7f..=0xff => return Err(Error::Invalid),
                _ => (),
            }
            self.pos += 1;
        }
    }
    fn key(&mut self, seen: u32) -> Result<&'a [u8]> {
        if seen != 0 {
            self.need(b',')?;
        }
        let name = self.string(false)?;
        self.need(b':')?;
        Ok(name)
    }
    fn number(&mut self, fractional_zeroes: bool) -> Result<u32> {
        self.skip();
        let mut n = 0u32;
        if !self.byte().is_ascii_digit() {
            return Err(Error::Invalid);
        }
        if self.byte() == b'0' {
            self.pos += 1;
        } else {
            while self.byte().is_ascii_digit() {
                n = n
                    .checked_mul(10)
                    .and_then(|x| x.checked_add((self.byte() - b'0') as u32))
                    .ok_or(Error::Range)?;
                self.pos += 1;
            }
        }
        if fractional_zeroes && self.byte() == b'.' {
            self.pos += 1;
            if self.byte() != b'0' {
                return Err(Error::Range);
            }
            while self.byte() == b'0' {
                self.pos += 1;
            }
        }
        Ok(n)
    }
    fn signed(&mut self) -> Result<i32> {
        let negative = self.eat(b'-');
        if negative && !self.byte().is_ascii_digit() {
            return Err(Error::Invalid);
        }
        let v = self.number(false)? as i64;
        i32::try_from(if negative { -v } else { v }).map_err(|_| Error::Range)
    }
    fn form(&mut self, resolve: &mut impl FnMut(&[u8], u32) -> Option<u32>) -> Result<u32> {
        self.need(b'{')?;
        let mut seen = 0;
        let mut name: &[u8] = b"";
        let mut id = 0u32;
        while !self.eat(b'}') {
            match self.key(seen)? {
                b"pluginName" => {
                    once(&mut seen, 1)?;
                    name = self.string(false)?;
                    if !(5..=259).contains(&name.len())
                        || name.starts_with(b" ")
                        || name.starts_with(b".")
                        || name
                            .iter()
                            .any(|&b| matches!(b, b'/' | b':' | b'*' | b'?' | b'|' | b'<' | b'>'))
                        || !name.get(name.len() - 4..).is_some_and(|s| {
                            s.eq_ignore_ascii_case(b".esm")
                                || s.eq_ignore_ascii_case(b".esp")
                                || s.eq_ignore_ascii_case(b".esl")
                        })
                    {
                        return Err(Error::BadForm);
                    }
                }
                b"formID" => {
                    once(&mut seen, 2)?;
                    let s = self.string(false)?;
                    let Some(digits) = s.strip_prefix(b"0x").or_else(|| s.strip_prefix(b"0X"))
                    else {
                        return Err(Error::BadForm);
                    };
                    if digits.is_empty() || digits.len() > 8 {
                        return Err(Error::BadForm);
                    }
                    for &b in digits {
                        let d = match b {
                            b'0'..=b'9' => b - b'0',
                            b'a'..=b'f' => b - b'a' + 10,
                            b'A'..=b'F' => b - b'A' + 10,
                            _ => return Err(Error::BadForm),
                        };
                        id = (id << 4) | d as u32;
                    }
                }
                _ => return Err(Error::Unsupported),
            }
        }
        if seen != 3 || id == 0 || id > 0x00ff_ffff {
            return Err(Error::BadForm);
        }
        resolve(name, id)
            .filter(|&r| r > 0 && r < 0xff00_0000)
            .ok_or(Error::Unresolved)
    }
    fn metadata(
        &mut self,
        r: &mut Rule,
        resolve: &mut impl FnMut(&[u8], u32) -> Option<u32>,
    ) -> Result<()> {
        self.need(b'{')?;
        let mut seen = 0;
        while !self.eat(b'}') {
            match self.key(seen)? {
                b"schema" => {
                    once(&mut seen, 1)?;
                    if self.number(false)? != 1 {
                        return Err(Error::Unsupported);
                    }
                }
                b"group" => {
                    once(&mut seen, 2)?;
                    r.group = self.form(resolve)?;
                }
                b"keyword" => {
                    once(&mut seen, 4)?;
                    r.keyword = if self.consume(b"null") {
                        0
                    } else {
                        self.form(resolve)?
                    };
                }
                b"view" => {
                    once(&mut seen, 8)?;
                    r.view = self.number(false)?;
                    if !matches!(r.view, 1 | 3) {
                        return Err(Error::Range);
                    }
                }
                _ => return Err(Error::Unsupported),
            }
        }
        if seen != 15 {
            return Err(Error::Missing);
        }
        if r.group == r.keyword {
            return Err(Error::Inconsistent);
        }
        Ok(())
    }
    fn numeric(&mut self) -> Result<u32> {
        self.need(b'{')?;
        let mut seen = 0;
        let mut value = 0;
        while !self.eat(b'}') {
            match self.key(seen)? {
                b"type" => {
                    once(&mut seen, 1)?;
                    if self.string(false)? != b"Static" {
                        return Err(Error::Unsupported);
                    }
                }
                b"value" => {
                    once(&mut seen, 2)?;
                    value = self.number(true)?;
                    if value == UNKNOWN {
                        return Err(Error::Range);
                    }
                }
                _ => return Err(Error::Unsupported),
            }
        }
        if seen != 3 {
            return Err(Error::Missing);
        }
        Ok(value)
    }
    fn conditions(
        &mut self,
        r: &mut Rule,
        resolve: &mut impl FnMut(&[u8], u32) -> Option<u32>,
        depth: u32,
    ) -> Result<u32> {
        if depth > 12 {
            return Err(Error::Depth);
        }
        self.need(b'[')?;
        let mut n = 0;
        while !self.eat(b']') {
            if n != 0 {
                self.need(b',')?;
            }
            self.condition(r, resolve, depth)?;
            n += 1;
        }
        if n == 0 && depth > 0 {
            return Err(Error::Missing);
        }
        Ok(n)
    }
    fn condition(
        &mut self,
        r: &mut Rule,
        resolve: &mut impl FnMut(&[u8], u32) -> Option<u32>,
        depth: u32,
    ) -> Result<()> {
        self.need(b'{')?;
        let mut seen = 0;
        let mut kind: &[u8] = b"";
        let mut negate = false;
        let mut form = 0;
        let mut children = 0;
        let mut op = 0;
        let mut number = 0;
        while !self.eat(b'}') {
            match self.key(seen)? {
                b"condition" => {
                    once(&mut seen, 1)?;
                    kind = self.string(false)?;
                }
                b"negated" => {
                    once(&mut seen, 2)?;
                    negate = self.boolean()?;
                }
                b"Form" => {
                    once(&mut seen, 4)?;
                    form = self.form(resolve)?;
                }
                b"conditions" => {
                    once(&mut seen, 8)?;
                    children = self.conditions(r, resolve, depth + 1)?;
                }
                b"comparison" => {
                    once(&mut seen, 16)?;
                    op = self.number(false)?;
                    if op > 5 {
                        return Err(Error::Range);
                    }
                }
                b"numericValue" => {
                    once(&mut seen, 32)?;
                    number = self.numeric()?;
                }
                _ => return Err(Error::Unsupported),
            }
        }
        match (kind, seen & !2) {
            (b"IsForm", 5) => r.emit(BY_REF, form)?,
            (b"IsActorBase", 5) => r.emit(BY_BASE, form)?,
            (b"IsRace", 5) => r.emit(BY_RACE, form)?,
            (b"IsEquipped", 5) => r.emit(WEAPON, form)?,
            (b"IsFirstPerson", 1) => r.emit(VIEW, 1)?,
            (b"IsThirdPerson", 1) => r.emit(VIEW, 3)?,
            (b"IsPlayer", 1) => r.emit(PLAYER, 0)?,
            (b"IsInCombat", 1) => r.emit(FLAG, COMBAT)?,
            (b"IsSneaking", 1) => r.emit(FLAG, SNEAK)?,
            (b"IsWeaponDrawn", 1) => r.emit(FLAG, DRAWN)?,
            (b"IsPlayerTeammate", 1) => r.emit(FLAG, TEAMMATE)?,
            (b"IsADS", 1) => r.emit(FLAG, ADS)?,
            (b"IsFemale", 1) => r.emit(FLAG, FEMALE)?,
            (b"CurrentMagazineAmmo", 49) => r.emit(AMMO + op, number)?,
            (b"Level", 49) => r.emit(LEVEL + op, number)?,
            (b"AND" | b"OR", 9) => {
                for _ in 1..children {
                    r.emit(if kind == b"AND" { ALL } else { ANY }, 0)?;
                }
            }
            _ => return Err(Error::Unsupported),
        }
        if negate {
            r.emit(NOT, 0)?;
        }
        Ok(())
    }
    fn top(
        &mut self,
        r: &mut Rule,
        resolve: &mut impl FnMut(&[u8], u32) -> Option<u32>,
    ) -> Result<()> {
        self.need(b'{')?;
        let mut seen = 0;
        while !self.eat(b'}') {
            match self.key(seen)? {
                b"name" => {
                    once(&mut seen, 1)?;
                    let name = self.string(true)?;
                    if name.len() > 255 || name.iter().all(|&b| b == b' ') {
                        return Err(Error::Range);
                    }
                }
                b"starfield" => {
                    once(&mut seen, 2)?;
                    self.metadata(r, resolve)?;
                }
                b"priority" => {
                    once(&mut seen, 4)?;
                    r.priority = self.signed()?;
                }
                b"disabled" => {
                    once(&mut seen, 8)?;
                    r.disabled = self.boolean()? as u32;
                }
                b"description" => {
                    once(&mut seen, 16)?;
                    self.string(true)?;
                }
                b"conditions" => {
                    once(&mut seen, 32)?;
                    let n = self.conditions(r, resolve, 0)?;
                    for _ in 1..n {
                        r.emit(ALL, 0)?;
                    }
                }
                name @ (b"interruptible"
                | b"replaceOnLoop"
                | b"replaceOnEcho"
                | b"replaceAnnotations"
                | b"exposeAnnotations") => {
                    once(
                        &mut seen,
                        match name {
                            b"interruptible" => 64,
                            b"replaceOnLoop" => 128,
                            b"replaceOnEcho" => 256,
                            b"replaceAnnotations" => 512,
                            _ => 1024,
                        },
                    )?;
                    if self.boolean()? {
                        return Err(Error::Unsupported);
                    }
                }
                _ => return Err(Error::Unsupported),
            }
        }
        self.skip();
        if self.pos != self.data.len() {
            return Err(Error::Invalid);
        }
        if seen & 3 != 3 {
            return Err(Error::Missing);
        }
        if r.count == 0 {
            r.emit(ALWAYS, 0)?;
        }
        Ok(())
    }
}
