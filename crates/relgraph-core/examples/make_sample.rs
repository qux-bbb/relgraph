//! Regenerates the embedded example export shipped with RelGraph.
//!
//! The example is a complete three-generation family: every child has both
//! parents recorded, so the family-tree layout has a clean branching shape.
//!
//! Usage: cargo run -p relgraph-core --example make_sample -- <output.json>

use std::{collections::BTreeMap, fs, path::PathBuf};

use relgraph_core::{
    Command, Gender, Library, LifeStatus, ParentInput, ParentNature, PartialDate, PartnerInput,
    PartnerNature, PartnerStatus, Period, PersonId, PersonInput, export_json,
};

fn date(value: &str) -> Option<PartialDate> {
    Some(value.parse().expect("valid sample date"))
}

fn person(name: &str, aliases: &[&str], gender: Gender, birth: &str, notes: &str) -> PersonInput {
    PersonInput {
        name: name.to_owned(),
        aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
        gender,
        life_status: LifeStatus::Living,
        birth_date: date(birth),
        death_date: None,
        notes: notes.to_owned(),
    }
}

fn main() {
    let output = PathBuf::from(std::env::args().nth(1).expect("usage: make_sample <output.json>"));
    let mut library = Library::empty();
    let mut ids: BTreeMap<&str, PersonId> = BTreeMap::new();
    let people = [
        person(
            "张建国",
            &["老张"],
            Gender::Male,
            "1955-03-12",
            "退休语文教师，喜欢下棋和写毛笔字。",
        ),
        person(
            "李秀兰",
            &["秀兰"],
            Gender::Female,
            "1958-07-08",
            "社区合唱团成员，擅长做本帮菜。",
        ),
        person(
            "张伟",
            &["大伟"],
            Gender::Male,
            "1982-04-21",
            "软件工程师，业余跑马拉松。",
        ),
        person("王芳", &[], Gender::Female, "1983-09-15", "中学英语老师。"),
        person(
            "张敏",
            &["敏敏"],
            Gender::Female,
            "1986-11-02",
            "平面设计师，现居杭州。",
        ),
        person("陈晨", &[], Gender::Male, "1985-01-30", "建筑摄影师。"),
        person(
            "张一凡",
            &["凡凡"],
            Gender::Male,
            "2010-05-16",
            "喜欢足球和编程，梦想做游戏设计师。",
        ),
        person(
            "张思雨",
            &["小雨"],
            Gender::Female,
            "2013-08-27",
            "喜欢画画和舞蹈，正在学钢琴。",
        ),
        person(
            "陈星",
            &["星星"],
            Gender::Female,
            "2016-09-03",
            "喜欢搭积木和讲故事，正在学游泳。",
        ),
    ];

    for (name, input) in [
        ("张建国", people[0].clone()),
        ("李秀兰", people[1].clone()),
        ("张伟", people[2].clone()),
        ("王芳", people[3].clone()),
        ("张敏", people[4].clone()),
        ("陈晨", people[5].clone()),
        ("张一凡", people[6].clone()),
        ("张思雨", people[7].clone()),
        ("陈星", people[8].clone()),
    ] {
        let before: Vec<PersonId> = library.people.keys().copied().collect();
        library = library
            .apply(Command::CreatePerson(input))
            .expect("valid sample person")
            .library;
        let id = library
            .people
            .keys()
            .find(|id| !before.contains(id))
            .copied()
            .expect("new person id");
        ids.insert(name, id);
    }

    let id = |name: &str| *ids.get(name).expect("known sample person");
    // Both parents are recorded for every child in the sample.
    for (parent, child) in [
        ("张建国", "张伟"),
        ("李秀兰", "张伟"),
        ("张建国", "张敏"),
        ("李秀兰", "张敏"),
        ("张伟", "张一凡"),
        ("王芳", "张一凡"),
        ("张伟", "张思雨"),
        ("王芳", "张思雨"),
        ("张敏", "陈星"),
        ("陈晨", "陈星"),
    ] {
        library = library
            .apply(Command::CreateParent(ParentInput {
                parent: id(parent),
                child: id(child),
                nature: ParentNature::Biological,
                note: String::new(),
            }))
            .expect("valid sample parent fact")
            .library;
    }
    for (a, b, start) in [
        ("张建国", "李秀兰", "1979-01"),
        ("张伟", "王芳", "2008-10"),
        ("张敏", "陈晨", "2012-05"),
    ] {
        library = library
            .apply(Command::CreatePartner(PartnerInput {
                a: id(a),
                b: id(b),
                nature: PartnerNature::Marriage,
                status: PartnerStatus::Ongoing,
                period: Period {
                    start: date(start),
                    end: None,
                },
                note: String::new(),
            }))
            .expect("valid sample partner fact")
            .library;
    }

    let json = export_json(&library, "示例 · 张氏一家").expect("export sample");
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).expect("create output directory");
    }
    fs::write(&output, json).expect("write sample export");
    println!(
        "wrote {} (people={}, parent_facts={}, partner_facts={}, relation_facts={})",
        output.display(),
        library.people.len(),
        library.parent_facts.len(),
        library.partner_facts.len(),
        library.relation_facts.len()
    );
}
