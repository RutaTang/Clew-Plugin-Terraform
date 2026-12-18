use crate::map::Map;
use crate::support::{case, project};

/// The cards of `map`, each as its first thing, how many things it stands
/// for and its column.
fn cards<'a>(map: &'a Map) -> Vec<(&'a str, usize, u32)> {
    let said = map.cards.iter();
    let mut said: Vec<(&str, usize, u32)> = said
        .map(|c| (c.things[0].address.as_str(), c.things.len(), c.column))
        .collect();
    said.sort();
    said
}

#[test]
fn what_uses_stands_left_of_what_is_used() {
    let shop = case("shop");
    let root = shop.module("").unwrap();
    let map = Map::of(root, false);
    assert!(map.about.is_none());
    for (from, to, _) in &map.lines {
        assert!(map.cards[*from].column < map.cards[*to].column);
    }
    let cards = cards(&map);
    // Few enough that each stands alone.
    assert!(cards.iter().all(|(_, things, _)| *things == 1));
    let column = |address: &str| {
        let card = cards.iter().find(|(first, _, _)| *first == address);
        card.map(|(_, _, column)| *column)
    };
    // The alarm rests on the database, that on its subnet group, and that
    // on the network, which everything rests on: at the right.
    assert_eq!(column("aws_cloudwatch_metric_alarm.database_cpu"), Some(0));
    assert_eq!(column("aws_db_instance.main"), Some(1));
    assert_eq!(column("aws_db_subnet_group.main"), Some(2));
    assert_eq!(column("module.network"), Some(3));
    // What uses nothing stands with it, however little rests on it.
    assert_eq!(column("aws_sns_topic.alerts"), Some(3));
    // What only hands values on is no card.
    assert_eq!(column("var.environment"), None);
    assert_eq!(column("local.name"), None);
}

#[test]
fn one_thing_between_its_users_and_what_it_uses() {
    let shop = case("shop");
    let root = shop.module("").unwrap();
    let database = root.find("aws_db_instance.main").unwrap();
    let map = Map::about(root, &[database], false);
    assert_eq!(map.about, Some(0));
    assert_eq!(
        cards(&map),
        [
            ("aws_cloudwatch_metric_alarm.database_cpu", 1, 0),
            ("aws_db_instance.main", 1, 1),
            ("aws_db_subnet_group.main", 1, 2),
            ("aws_security_group.database", 1, 2),
            ("module.api", 1, 0),
        ]
    );
    let via = |address: &str| {
        let line = map.lines.iter().find(|(from, to, _)| {
            let ends = [&map.cards[*from], &map.cards[*to]];
            ends.iter().any(|card| card.things[0].address == address)
        });
        line.map(|(_, _, via)| via.as_str())
    };
    assert_eq!(via("module.api"), Some("database"));
    assert_eq!(
        via("aws_db_subnet_group.main"),
        Some("db_subnet_group_name")
    );
}

#[test]
fn things_that_use_each_other_in_a_ring_still_end() {
    let ring = project(&[(
        "main.tf",
        r#"
resource "aws_security_group" "a" {
  description = aws_security_group.b.id
}
resource "aws_security_group" "b" {
  description = aws_security_group.a.id
}
"#,
    )]);
    let map = Map::of(ring.module("").unwrap(), false);
    assert_eq!(map.cards.len(), 2);
    assert_eq!(map.lines.len(), 2);
    assert!(map.cards.iter().all(|card| card.column < 4));
}

#[test]
fn a_long_chain_has_four_columns() {
    // Each rests on the next: six deep.
    let names = ["a", "b", "c", "d", "e", "f"];
    let mut text = String::new();
    for pair in names.windows(2) {
        let (this, next) = (pair[0], pair[1]);
        text += &format!(
            "resource \"aws_instance\" \"{this}\" {{\n  ami = aws_instance.{next}.id\n}}\n"
        );
    }
    text += "resource \"aws_instance\" \"f\" {}\n";
    let chain = project(&[("main.tf", &text)]);
    let map = Map::of(chain.module("").unwrap(), false);
    // Neighbours share a column, as evenly as six go into four; what all
    // rests on keeps its own, at the right.
    assert_eq!(
        cards(&map),
        [
            ("aws_instance.a", 1, 0),
            ("aws_instance.b", 1, 0),
            ("aws_instance.c", 1, 1),
            ("aws_instance.d", 1, 1),
            ("aws_instance.e", 1, 2),
            ("aws_instance.f", 1, 3),
        ]
    );
}

/// A network of the size real ones have: one VPC, and thirteen each of
/// subnets, route tables and what joins the two.
fn network() -> String {
    let mut text = String::from("resource \"aws_vpc\" \"this\" {}\n");
    for n in 0..13 {
        text += &format!(
            "resource \"aws_subnet\" \"s{n}\" {{\n  vpc_id = aws_vpc.this.id\n}}\n\
             resource \"aws_route_table\" \"t{n}\" {{\n  vpc_id = aws_vpc.this.id\n}}\n\
             resource \"aws_route_table_association\" \"a{n}\" {{\n  subnet_id = aws_subnet.s{n}.id\n  route_table_id = aws_route_table.t{n}.id\n}}\n"
        );
    }
    text
}

#[test]
fn much_of_one_sort_stands_on_one_card() {
    let text = network();
    let big = project(&[("main.tf", &text)]);
    let module = big.module("").unwrap();
    let map = Map::of(module, false);
    // Forty things, four cards.
    assert_eq!(
        cards(&map),
        [
            ("aws_route_table.t0", 13, 1),
            ("aws_route_table_association.a0", 13, 0),
            ("aws_subnet.s0", 13, 1),
            ("aws_vpc.this", 1, 2),
        ]
    );
    let mut lines: Vec<(&str, &str, &str)> = map
        .lines
        .iter()
        .map(|(from, to, via)| {
            let of = |n: &usize| map.cards[*n].things[0].of.as_str();
            (of(from), of(to), via.as_str())
        })
        .collect();
    lines.sort();
    assert_eq!(
        lines,
        [
            ("aws_route_table", "aws_vpc", "vpc_id"),
            (
                "aws_route_table_association",
                "aws_route_table",
                "route_table_id"
            ),
            ("aws_route_table_association", "aws_subnet", "subnet_id"),
            ("aws_subnet", "aws_vpc", "vpc_id"),
        ]
    );
}

#[test]
fn a_side_with_much_on_it_is_said_by_sort() {
    let text = network();
    let big = project(&[("main.tf", &text)]);
    let module = big.module("").unwrap();
    // What uses the VPC is twenty-six things of two sorts.
    let vpc = module.find("aws_vpc.this").unwrap();
    let map = Map::about(module, &[vpc], false);
    assert_eq!(map.about, Some(0));
    assert_eq!(
        cards(&map),
        [
            ("aws_route_table.t0", 13, 0),
            ("aws_subnet.s0", 13, 0),
            ("aws_vpc.this", 1, 1)
        ]
    );
    // All of a sort, each on its own card, between the two sides: one of
    // them is said by sort, the other has one card.
    let tables: Vec<_> = module
        .things
        .iter()
        .filter(|t| t.of == "aws_route_table")
        .collect();
    let map = Map::about(module, &tables, false);
    assert_eq!(map.about, None);
    let said = cards(&map);
    assert_eq!(said.len(), 15);
    assert_eq!(said[13], ("aws_route_table_association.a0", 13, 0));
    assert_eq!(said[14], ("aws_vpc.this", 1, 2));
    assert!(said[..13]
        .iter()
        .all(|(_, things, column)| (*things, *column) == (1, 1)));
    assert_eq!(map.lines.len(), 26);
    assert!(map
        .cards
        .iter()
        .all(|card| card.whole == (card.column != 1)));
}

#[test]
fn levels_share_columns_where_few_lines_stay_inside() {
    // Two things rest on a third, which rests on a chain of three: with
    // three columns, the chain's own lines are the ones left inside.
    let text = r#"
resource "aws_instance" "top_a" {
  ami = aws_instance.middle.id
}
resource "aws_instance" "top_b" {
  ami = aws_instance.middle.id
}
resource "aws_instance" "top_c" {
  ami = aws_instance.middle.id
}
resource "aws_instance" "middle" {
  ami = aws_instance.low.id
}
resource "aws_instance" "low" {
  ami = aws_instance.lower.id
}
resource "aws_instance" "lower" {
  ami = aws_instance.lowest.id
}
resource "aws_instance" "lowest" {}
"#;
    let deep = project(&[("main.tf", text)]);
    let map = Map::of(deep.module("").unwrap(), true);
    // Asked to stand by sort, they are one card: nothing to draw between.
    assert_eq!(map.cards.len(), 1);
    assert!(map.lines.is_empty());
    let map = Map::of(deep.module("").unwrap(), false);
    let inside = map
        .lines
        .iter()
        .filter(|(from, to, _)| map.cards[*from].column == map.cards[*to].column);
    // Five levels in four columns: one line stays inside a column, and
    // not one of the three that fan out.
    assert_eq!(inside.count(), 1);
    let column = |name: &str| {
        let card = map.cards.iter().find(|c| c.things[0].name == name);
        card.map(|c| c.column)
    };
    assert_eq!(column("top_a"), Some(0));
    assert_eq!(column("middle"), Some(1));
}
