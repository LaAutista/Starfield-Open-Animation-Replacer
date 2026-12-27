use sfoar_rules::*;
const IDLE: &[u8] = include_bytes!("../../examples/rules/SFOAR/Workshop/10-Idle/config.json");
const COMBAT_RULE: &[u8] =
    include_bytes!("../../examples/rules/SFOAR/Workshop/20-Combat/config.json");

fn parse(data: &[u8]) -> Result<Rule, (Error, usize)> {
    Rule::parse(data, |name, id| match name {
        b"SFOARWorkshop.esm" => Some(0x81000000 | id),
        b"Starfield.esm" => Some(id),
        _ => None,
    })
}
fn actor() -> Snapshot {
    Snapshot {
        actor: 0x81000903,
        base: 0x81000900,
        race: 0x81000904,
        group: 0x81000a02,
        view: 3,
        weapon: 0,
        flags: 0,
        level: 17,
        magazine: UNKNOWN,
    }
}
fn with(conditions: &str) -> String {
    format!(
        r#"{{"conditions":[{conditions}],"name":"test","starfield":{{"keyword":{{"formID":"0xa00","pluginName":"SFOARWorkshop.esm"}},"schema":1,"group":{{"pluginName":"SFOARWorkshop.esm","formID":"0xa02"}},"view":3}}}}"#
    )
}
fn condition(body: &str) -> Rule {
    parse(with(body).as_bytes()).unwrap()
}

#[test]
fn packaged_rules() {
    let mut rules = [parse(IDLE).unwrap(), parse(COMBAT_RULE).unwrap()];
    for _ in 0..2 {
        let mut c = actor();
        assert_eq!(select(&rules, &c), 0x81000a00);
        c.flags = COMBAT;
        assert_eq!(select(&rules, &c), 0);
        c.flags = 0;
        assert_eq!(select(&rules, &c), 0x81000a00);
        for invalid in [
            Snapshot {
                actor: 0x81000a01,
                ..c
            },
            Snapshot {
                race: 0x82000904,
                ..c
            },
            Snapshot {
                base: 0x81000901,
                ..c
            },
            Snapshot {
                group: 0x82000a02,
                ..c
            },
            Snapshot { view: 1, ..c },
            Snapshot { flags: 0x100, ..c },
            Snapshot { actor: 0, ..c },
            Snapshot { base: UNKNOWN, ..c },
        ] {
            assert_eq!(0, select(&rules, &invalid));
        }
        rules.reverse();
    }
}
#[test]
fn precedence_and_partial_facts() {
    let mut a = condition("");
    let mut b = condition(r#"{"negated":true,"condition":"IsADS"}"#);
    b.keyword = 123;
    assert_eq!(select(&[a.clone(), b.clone()], &actor()), a.keyword);
    assert_eq!(select(&[b.clone(), a.clone()], &actor()), 0);
    b.priority = 1;
    let mut ctx = actor();
    ctx.flags = HAS_ADS;
    assert_eq!(select(&[a.clone(), b.clone()], &ctx), 123);
    ctx.flags |= ADS;
    assert_eq!(select(&[a.clone(), b.clone()], &ctx), a.keyword);
    a.disabled = 1;
    assert_eq!(select(&[a, b], &ctx), 0);
}
#[test]
fn nested_and_negated() {
    let r = condition(
        r#"{"conditions":[{"condition":"IsInCombat"},{"negated":true,"condition":"IsADS"}],"condition":"OR"},{"condition":"AND","negated":true,"conditions":[{"condition":"IsFemale"},{"condition":"IsSneaking"}]}"#,
    );
    let mut c = actor();
    assert_eq!(r.evaluate(&c), Truth::Unknown);
    c.flags = COMBAT;
    assert_eq!(r.evaluate(&c), Truth::Yes);
    c.flags |= SNEAK;
    assert_eq!(r.evaluate(&c), Truth::Unknown);
    c.flags |= SEX_KNOWN | FEMALE;
    assert_eq!(r.evaluate(&c), Truth::No);
}
#[test]
fn flags_and_subjects() {
    let r = condition(
        r#"{"condition":"IsPlayer"},{"condition":"IsSneaking"},{"condition":"IsWeaponDrawn"},{"condition":"IsPlayerTeammate"},{"condition":"IsFirstPerson","negated":true},{"condition":"IsEquipped","Form":{"pluginName":"Starfield.esm","formID":"0xAC"}}"#,
    );
    let c = Snapshot {
        actor: 20,
        flags: TEAMMATE | DRAWN | SNEAK,
        weapon: 0xac,
        ..actor()
    };
    assert_eq!(r.evaluate(&c), Truth::Yes);
    for f in [TEAMMATE, DRAWN, SNEAK] {
        assert_eq!(
            r.evaluate(&Snapshot {
                flags: c.flags ^ f,
                ..c
            }),
            Truth::No
        );
    }
    assert_eq!(
        r.evaluate(&Snapshot {
            weapon: UNKNOWN,
            ..c
        }),
        Truth::Unknown
    );
    assert_eq!(r.evaluate(&Snapshot { weapon: 0, ..c }), Truth::No);
}
#[test]
fn all_numeric_operators() {
    for name in ["CurrentMagazineAmmo", "Level"] {
        for op in 0..6 {
            let r = condition(&format!(
                r#"{{"condition":"{name}","comparison":{op},"numericValue":{{"type":"Static","value":17.0}}}}"#
            ));
            for i in [0, 16, 17, 18, 999] {
                let c = Snapshot {
                    level: i,
                    magazine: i,
                    ..actor()
                };
                assert_eq!(
                    r.evaluate(&c),
                    Truth::from([i == 17, i != 17, i > 17, i >= 17, i < 17, i <= 17][op])
                );
            }
            assert_eq!(
                r.evaluate(&Snapshot {
                    level: UNKNOWN,
                    magazine: UNKNOWN,
                    ..actor()
                }),
                Truth::Unknown
            );
        }
    }
}
#[test]
fn errors_and_truncation() {
    let source = std::str::from_utf8(IDLE).unwrap().trim();
    for n in 0..source.len() {
        assert!(parse(&source.as_bytes()[..n]).is_err());
    }
    for (key, bad) in [
        ("100", "100.2"),
        ("100", "01"),
        ("100", "- 123"),
        ("100", "2147483648"),
        ("100", "-2147483649"),
        ("100", "100,\"priority\":5"),
        ("100", "100,\"replaceOnLoop\":true"),
        ("100", "100,\"bad\":null"),
        ("false", "false,"),
        ("false", "FALSE"),
        ("0x903", "0xFF000903"),
        ("0x903", "0X"),
        ("0x903", "0xZZ"),
        ("SFOARWorkshop.esm", "../bad.esm"),
        ("SFOARWorkshop.esm", "other.esm"),
        ("IsThirdPerson", "IsInPowerArmor"),
        ("IsForm", "IsInCombat"),
        ("0xA00", "0xA02"),
    ] {
        assert!(parse(source.replace(key, bad).as_bytes()).is_err(), "{bad}");
    }
    assert_eq!(
        parse(source.replace("100", "-2147483648").as_bytes())
            .unwrap()
            .priority,
        i32::MIN
    );
    assert!(parse((source.to_owned() + "\0").as_bytes()).is_err());
    assert!(parse(format!("\u{feff}{source}").as_bytes()).is_ok());
    let mut group = String::from(r#"{"condition":"IsThirdPerson"}"#);
    for _ in 0..12 {
        group = format!(r#"{{"condition":"AND","conditions":[{group}]}}"#);
    }
    assert!(parse(with(&group).as_bytes()).is_ok());
    group = format!(r#"{{"condition":"AND","conditions":[{group}]}}"#);
    assert_eq!(parse(with(&group).as_bytes()).unwrap_err().0, Error::Depth);
    assert_eq!(
        parse(with(&[r#"{"condition":"IsPlayer"}"#; 65].join(",")).as_bytes())
            .unwrap_err()
            .0,
        Error::Limit
    );
}
#[test]
fn every_single_byte_mutation_is_bounded() {
    for idx in 0..IDLE.len() {
        let mut data = IDLE.to_vec();
        for ch in [
            0, 0xff, b',', b'0', b']', b'{', b'"', b':', b'\\', b' ', b'-', b'1', b'.',
        ] {
            data[idx] = ch;
            if let Ok(rule) = parse(&data) {
                let out = select(&[rule], &actor());
                assert!(out == 0 || out >> 24 == 0x81);
            }
        }
    }
}
