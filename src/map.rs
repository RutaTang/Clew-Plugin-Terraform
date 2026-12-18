//! What uses what in a module, as the cards and lines of a diagram.
//!
//! A diagram is read only while it is small, and a card has little room.
//! So where a module has much, a card is every thing of one sort, which
//! leads to a diagram of them alone; and a diagram has few columns, however
//! long the chain of what rests on what.

use std::collections::BTreeMap;

use crate::config::{Kind, Module, Thing};

/// The most columns of a diagram whose cards are things, said by their
/// names; and of one whose cards are sorts, said in words, which are longer
/// and need the wider card.
const NAMED: usize = 4;
const SORTED: usize = 3;

/// From how many things on a module's stand together by their sort; and
/// from how many on those do that use a thing, or are used by it.
const DENSE: usize = 24;
const SIDE: usize = 8;

/// A chain of more levels than this is not weighed for where to part it.
const LEVELS: usize = 64;

/// A card: one thing, or every thing of a sort.
pub struct Card<'a> {
    pub things: Vec<&'a Thing>,
    /// Who uses stands left of what is used.
    pub column: u32,
    /// Whether it stands for its sort and is said by it. Else it is one
    /// thing, said by its name.
    pub whole: bool,
}

pub struct Map<'a> {
    pub cards: Vec<Card<'a>>,
    /// From a card to one it uses, and the arguments it is used in.
    pub lines: Vec<(usize, usize, String)>,
    /// The card it is all about, where it is about one.
    pub about: Option<usize>,
}

/// Whether a thing of `kind` is a card: what is made, looked up or called.
/// What only hands values on is not.
pub fn drawn(kind: Kind) -> bool {
    matches!(kind, Kind::Resource | Kind::Data | Kind::Call)
}

/// What things stand together by: a resource's type, a data source's type
/// after `data.`; a call is alone of its sort. It is also what the page of
/// a sort is asked for by.
pub fn sort(thing: &Thing) -> String {
    match thing.kind {
        Kind::Data => format!("data.{}", thing.of),
        Kind::Resource => thing.of.clone(),
        _ => thing.address.clone(),
    }
}

/// What `thing` uses that is a card, with the arguments it is used in.
fn used<'a>(module: &'a Module, thing: &'a Thing) -> Vec<(&'a Thing, Vec<&'a str>)> {
    let all = module.used_by(thing, false).into_iter();
    all.filter_map(|(address, via)| {
        let to = module.find(address).filter(|t| drawn(t.kind))?;
        Some((to, via))
    })
    .collect()
}

/// Things and what of them uses what, before they are set on cards.
#[derive(Default)]
struct Web<'a> {
    things: Vec<&'a Thing>,
    places: BTreeMap<&'a str, usize>,
    /// From one to one it uses, by which arguments.
    lines: Vec<(usize, usize, Vec<&'a str>)>,
}

impl<'a> Web<'a> {
    fn place(&mut self, thing: &'a Thing) -> usize {
        let next = self.things.len();
        let at = *self.places.entry(&thing.address).or_insert(next);
        if at == next {
            self.things.push(thing);
        }
        at
    }

    fn line(&mut self, from: &'a Thing, to: &'a Thing, via: Vec<&'a str>) {
        let line = (self.place(from), self.place(to), via);
        self.lines.push(line);
    }

    /// The cards of it, the card each thing stands on, and its lines
    /// between the cards. A thing `together` gives a side stands on one
    /// card with the others of its sort on that side. A line between two
    /// things of one card is not drawn.
    #[allow(clippy::type_complexity)]
    fn cards(
        self,
        together: impl Fn(usize) -> Option<u32>,
    ) -> (Vec<Vec<&'a Thing>>, Vec<usize>, Vec<(usize, usize, String)>) {
        let mut cards: Vec<Vec<&Thing>> = Vec::new();
        let mut sorts: BTreeMap<(u32, String), usize> = BTreeMap::new();
        let mut on = Vec::new();
        for (n, thing) in self.things.iter().enumerate() {
            let card = match together(n) {
                Some(side) => *sorts.entry((side, sort(thing))).or_insert(cards.len()),
                None => cards.len(),
            };
            if card == cards.len() {
                cards.push(Vec::new());
            }
            cards[card].push(*thing);
            on.push(card);
        }
        let mut lines: BTreeMap<(usize, usize), Vec<&str>> = BTreeMap::new();
        for (from, to, via) in self.lines {
            let (from, to) = (on[from], on[to]);
            if from == to {
                continue;
            }
            let said = lines.entry((from, to)).or_default();
            for argument in via {
                if !said.contains(&argument) {
                    said.push(argument);
                }
            }
        }
        let lines = lines
            .into_iter()
            .map(|((from, to), via)| (from, to, via.join(", ")));
        (cards, on, lines.collect())
    }
}

/// How far each card is from what uses nothing: one more than the farthest
/// card it uses. What uses each other in a ring, which Terraform refuses,
/// ends after as many rounds as there are cards.
fn far(cards: usize, lines: &[(usize, usize, String)]) -> Vec<usize> {
    let mut far = vec![0; cards];
    for _ in 0..cards {
        let mut moved = false;
        for (from, to, _) in lines {
            if far[*from] <= far[*to] {
                far[*from] = far[*to] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    far
}

/// The column of each card, `most` of them at the most: what uses nothing
/// at the right, and left of it what rests on it, by how far. Where that
/// is farther than there are columns, neighbouring levels share one: those
/// that leave the fewest lines inside a column, and of those the ones that
/// fill the columns most evenly.
fn columns(far: &[usize], lines: &[(usize, usize, String)], most: usize) -> Vec<u32> {
    let levels = far.iter().max().map_or(0, |f| f + 1);
    if levels <= most {
        return far.iter().map(|f| (levels - 1 - f) as u32).collect();
    }
    if levels > LEVELS {
        let last = most - 1;
        return far.iter().map(|f| (last - (*f).min(last)) as u32).collect();
    }
    // The lines between two levels, and the cards of each.
    let mut between = vec![vec![0usize; levels]; levels];
    for (from, to, _) in lines {
        let (a, b) = (far[*from], far[*to]);
        between[a.min(b)][a.max(b)] += 1;
    }
    let mut stand = vec![0usize; levels];
    for level in far {
        stand[*level] += 1;
    }
    // What it costs to put the levels `low..=high` in one column: the
    // lines inside it, then how full it is.
    let mut cost = vec![vec![(0usize, 0usize); levels]; levels];
    for low in 0..levels {
        let (mut inside, mut cards) = (0, 0);
        for high in low..levels {
            inside += (low..=high).map(|a| between[a][high]).sum::<usize>();
            cards += stand[high];
            cost[low][high] = (inside, cards * cards);
        }
    }
    // The least cost of the levels up to each in so many columns, and
    // where the last of those columns begins.
    let mut best = vec![vec![((usize::MAX, usize::MAX), 0usize); levels]; most];
    for high in 0..levels {
        best[0][high] = (cost[0][high], 0);
    }
    for column in 1..most {
        for high in column..levels {
            for low in column..=high {
                let (before, _) = best[column - 1][low - 1];
                let (here, room) = cost[low][high];
                let all = (before.0 + here, before.1 + room);
                if all < best[column][high].0 {
                    best[column][high] = (all, low);
                }
            }
        }
    }
    let mut of = vec![0u32; levels];
    let mut high = levels - 1;
    for column in (0..most).rev() {
        let low = best[column][high].1;
        for level in &mut of[low..=high] {
            *level = (most - 1 - column) as u32;
        }
        if low == 0 {
            break;
        }
        high = low - 1;
    }
    far.iter().map(|f| of[*f]).collect()
}

impl<'a> Map<'a> {
    /// Everything in `module` that uses anything or is used: what all else
    /// rests on at the right, and left of it what rests on it. Its cards
    /// are sorts where it has much, or where `together` asks for it.
    pub fn of(module: &'a Module, together: bool) -> Map<'a> {
        let mut web = Web::default();
        for thing in module.things.iter().filter(|t| drawn(t.kind)) {
            for (to, via) in used(module, thing) {
                web.line(thing, to, via);
            }
        }
        let whole = together || web.things.len() > DENSE;
        let (cards, _, lines) = web.cards(|_| whole.then_some(0));
        let far = far(cards.len(), &lines);
        let most = match whole {
            true => SORTED,
            false => NAMED,
        };
        let columns = columns(&far, &lines, most);
        let cards = cards.into_iter().zip(columns);
        Map {
            cards: cards
                .map(|(things, column)| Card {
                    things,
                    column,
                    whole,
                })
                .collect(),
            lines,
            about: None,
        }
    }

    /// `about`, one thing or all of a sort, each on its card between what
    /// uses them and what they use. The cards beside them are sorts where
    /// a side has much, or where `together` asks for it.
    pub fn about(module: &'a Module, about: &[&'a Thing], together: bool) -> Map<'a> {
        let is_about = |thing: &Thing| about.iter().any(|a| a.address == thing.address);
        let mut web = Web::default();
        for thing in about {
            web.place(thing);
        }
        // Who uses them, then what they use: a thing that does both, in a
        // ring, is said among those who use.
        for user in module
            .things
            .iter()
            .filter(|t| drawn(t.kind) && !is_about(t))
        {
            for (to, via) in used(module, user) {
                if is_about(to) {
                    web.line(user, to, via);
                }
            }
        }
        let users = web.things.len();
        for thing in about {
            for (to, via) in used(module, thing) {
                let user = web
                    .places
                    .get(to.address.as_str())
                    .is_some_and(|n| *n < users);
                if !is_about(to) && !user {
                    web.line(thing, to, via);
                }
            }
        }
        let all = web.things.len();
        // The column of each thing: who uses, what it is about, what is
        // used.
        let side = |n: usize| match n {
            n if n < about.len() => 1,
            n if n < users => 0,
            _ => 2,
        };
        let whole = together || users - about.len() > SIDE || all - users > SIDE;
        let (cards, on, lines) = web.cards(|n| match side(n) {
            1 => None,
            side => whole.then_some(side),
        });
        let mut columns = vec![1; cards.len()];
        for n in 0..all {
            columns[on[n]] = side(n);
        }
        let cards = cards.into_iter().zip(columns);
        Map {
            cards: cards
                .map(|(things, column)| Card {
                    things,
                    column,
                    whole: whole && column != 1,
                })
                .collect(),
            lines,
            about: (about.len() == 1).then_some(0),
        }
    }
}
