//! Bounded OAR condition compiler and selection engine for Starfield.
//! No heap, global state, engine pointers, I/O or platform-specific system calls.
#![no_std]

mod json;

pub const MAX_OPS: usize = 128;
pub const MAX_CONFIG: usize = 65536;
pub const MAX_RULES: usize = 512;
pub const UNKNOWN: u32 = u32::MAX;
pub const VERSION: u32 = 4;
pub const COMBAT: u32 = 1;
pub const SNEAK: u32 = 2;
pub const DRAWN: u32 = 4;
pub const TEAMMATE: u32 = 8;
pub const HAS_ADS: u32 = 16;
pub const ADS: u32 = 32;
pub const FEMALE: u32 = 64;
pub const SEX_KNOWN: u32 = 128;
pub const FLAGS: u32 = 255;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Snapshot {
    pub actor: u32,
    pub base: u32,
    pub race: u32,
    pub group: u32,
    pub view: u32,
    pub weapon: u32,
    pub flags: u32,
    pub level: u32,
    pub magazine: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Op {
    tag: u32,
    value: u32,
}

#[derive(Clone, Debug)]
#[repr(C)]
pub struct Rule {
    pub group: u32,
    pub view: u32,
    pub keyword: u32,
    pub priority: i32,
    pub disabled: u32,
    count: u32,
    program: [Op; MAX_OPS],
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            group: 0,
            view: 0,
            keyword: 0,
            priority: 0,
            disabled: 0,
            count: 0,
            program: [Op::default(); MAX_OPS],
        }
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Invalid = 1,
    Unsupported = 2,
    Duplicate = 3,
    Missing = 4,
    BadForm = 5,
    Unresolved = 6,
    Range = 7,
    Depth = 8,
    Limit = 9,
    Inconsistent = 10,
}

const ALWAYS: u32 = 1;
const BY_REF: u32 = 2;
const BY_BASE: u32 = 3;
const BY_RACE: u32 = 4;
const WEAPON: u32 = 5;
const VIEW: u32 = 6;
const FLAG: u32 = 7;
const PLAYER: u32 = 8;
const NOT: u32 = 9;
const ALL: u32 = 10;
const ANY: u32 = 11;
const AMMO: u32 = 12; // Six comparison opcodes each.
const LEVEL: u32 = 18;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Truth {
    No,
    Yes,
    Unknown,
}

impl Truth {
    fn negate(self) -> Self {
        match self {
            Self::No => Self::Yes,
            Self::Yes => Self::No,
            Self::Unknown => Self::Unknown,
        }
    }
    fn combine(self, other: Self, any: bool) -> Self {
        let decisive = Self::from(any);
        if self == decisive || other == decisive {
            decisive
        } else if self == Self::Unknown || other == Self::Unknown {
            Self::Unknown
        } else {
            self
        }
    }
}

impl From<bool> for Truth {
    fn from(value: bool) -> Self {
        if value { Self::Yes } else { Self::No }
    }
}

fn compare(op: u32, left: u32, right: u32) -> Truth {
    if left == UNKNOWN {
        return Truth::Unknown;
    }
    Truth::from(match op {
        0 => left == right,
        1 => left != right,
        2 => left > right,
        3 => left >= right,
        4 => left < right,
        5 => left <= right,
        _ => return Truth::Unknown,
    })
}

impl Rule {
    fn emit(&mut self, tag: u32, value: u32) -> Result<(), Error> {
        let op = self
            .program
            .get_mut(self.count as usize)
            .ok_or(Error::Limit)?;
        *op = Op { tag, value };
        self.count += 1;
        Ok(())
    }

    pub fn parse(
        bytes: &[u8],
        mut resolve: impl FnMut(&[u8], u32) -> Option<u32>,
    ) -> Result<Self, (Error, usize)> {
        let mut result = Self::default();
        json::parse(bytes, &mut result, &mut resolve)?;
        Ok(result)
    }

    pub fn evaluate(&self, c: &Snapshot) -> Truth {
        if self.disabled != 0 || c.group != self.group || c.view != self.view {
            return Truth::No;
        }
        let mut stack = [Truth::Unknown; MAX_OPS];
        let mut n = 0usize;
        let Some(code) = self.program.get(..self.count as usize) else {
            return Truth::Unknown;
        };
        for &Op { tag, value } in code {
            let q = match tag {
                ALWAYS => Truth::Yes,
                BY_REF => compare(0, c.actor, value),
                BY_BASE => compare(0, c.base, value),
                BY_RACE => compare(0, c.race, value),
                WEAPON => compare(0, c.weapon, value),
                VIEW => Truth::from(c.view == value),
                PLAYER => Truth::from(c.actor == 0x14),
                FLAG if value == ADS && c.flags & HAS_ADS == 0 => Truth::Unknown,
                FLAG if value == FEMALE && c.flags & SEX_KNOWN == 0 => Truth::Unknown,
                FLAG => Truth::from(c.flags & value != 0),
                NOT if n > 0 => {
                    n -= 1;
                    let Some(&term) = stack.get(n) else {
                        return Truth::Unknown;
                    };
                    term.negate()
                }
                ALL | ANY if n >= 2 => {
                    n -= 2;
                    let Some(&[left, right]) = stack.get(n..n + 2) else {
                        return Truth::Unknown;
                    };
                    left.combine(right, tag == ANY)
                }
                AMMO..LEVEL => compare(tag - AMMO, c.magazine, value),
                LEVEL..=23 => compare(tag - LEVEL, c.level, value),
                _ => return Truth::Unknown,
            };
            let Some(out) = stack.get_mut(n) else {
                return Truth::Unknown;
            };
            *out = q;
            n += 1;
        }
        if n == 1 { stack[0] } else { Truth::Unknown }
    }
}

/// The winning rule is the first in deterministic filename order on a priority tie.
/// An unknown predicate at the winning priority must preserve the original set.
pub fn select(rules: &[Rule], c: &Snapshot) -> u32 {
    if rules.len() > MAX_RULES
        || c.group == 0
        || c.group >= 0xff00_0000
        || !matches!(c.view, 1 | 3)
        || c.actor == 0
        || c.actor == UNKNOWN
        || c.base == 0
        || c.base == UNKNOWN
        || c.race == 0
        || c.race == UNKNOWN
        || c.flags & !FLAGS != 0
    {
        return 0;
    }
    let mut winner: Option<(i32, u32)> = None;
    for r in rules {
        if matches!(winner,Some((p,_)) if p>=r.priority) {
            continue;
        }
        match r.evaluate(c) {
            Truth::No => (),
            Truth::Yes => winner = Some((r.priority, r.keyword)),
            Truth::Unknown => winner = Some((r.priority, 0)),
        }
    }
    winner.map_or(0, |(_, id)| id)
}

pub type Lookup = unsafe extern "win64" fn(*const (), *const u8, u32, u32) -> u32;

/// # Safety
/// The host must pass a readable buffer of len bytes and aligned, writable output
/// storage. Resolver must remain valid for this call. It may not retain the slice.
#[unsafe(no_mangle)]
pub unsafe extern "win64" fn sfoar_compile(
    bytes: *const u8,
    len: u32,
    context: *const (),
    resolver: Option<Lookup>,
    out: *mut Rule,
    position: *mut u32,
) -> u32 {
    if out.is_null()
        || bytes.is_null()
        || position.is_null()
        || len == 0
        || len as usize > MAX_CONFIG
    {
        return Error::Invalid as u32;
    }
    let Some(lookup) = resolver else {
        return Error::Invalid as u32;
    };
    let data = unsafe { core::slice::from_raw_parts(bytes, len as usize) };
    let mut resolve = |name: &[u8], id: u32| {
        let r = unsafe { lookup(context, name.as_ptr(), name.len() as u32, id) };
        (r != 0 && r < 0xff00_0000).then_some(r)
    };
    match Rule::parse(data, &mut resolve) {
        Ok(rule) => {
            unsafe {
                out.write(rule);
                position.write(0)
            };
            0
        }
        Err((err, pos)) => {
            unsafe { position.write(pos as u32) };
            err as u32
        }
    }
}

/// # Safety
/// The rule slice and snapshot must be valid, aligned, immutable for this call,
/// initialized by the corresponding compiler, and may be freed afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "win64" fn sfoar_choose(
    rules: *const Rule,
    len: u32,
    state: *const Snapshot,
) -> u32 {
    if rules.is_null() || state.is_null() || len as usize > MAX_RULES {
        return 0;
    }
    unsafe { select(core::slice::from_raw_parts(rules, len as usize), &*state) }
}

const _: () =
    assert!(core::mem::size_of::<Rule>() == 1048 && core::mem::size_of::<Snapshot>() == 36);

/// Only persistent reference conditions are supported. A misspelled form must
/// fail compilation even under negation. The host maps these semantic roles to
/// the game's real type codes and checks the typed objects, without retaining one.
pub type FormCheck = unsafe extern "win64" fn(u32, u32) -> u32;

/// # Safety
/// Pass a valid rule from sfoar_compile. The callback may only query the
/// current engine, must not raise an exception or mutate the rule.
#[unsafe(no_mangle)]
pub unsafe extern "win64" fn sfoar_validate(rule: *const Rule, check: Option<FormCheck>) -> u32 {
    let (Some(rule), Some(check)) = (unsafe { rule.as_ref() }, check) else {
        return 0;
    };
    let Some(ops) = rule.program.get(..rule.count as usize) else {
        return 0;
    };
    let valid = |id, role| unsafe { check(id, role) == 1 };
    if !valid(rule.group, 1) || (rule.keyword != 0 && !valid(rule.keyword, 2)) {
        return 0;
    }
    for &Op { tag, value } in ops {
        let role = match tag {
            BY_REF => 3,
            BY_BASE => 4,
            BY_RACE => 5,
            WEAPON => 6,
            _ => continue,
        };
        if !valid(value, role) {
            return 0;
        }
    }
    1
}
