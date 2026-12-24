//! Plain names for street models. The game only gives them a code, such as
//! `a_m_o_aa_tourist_swim_mixed_high_00`: group, sex, age, type, clothes, build.
//! The last word (low, mid, high) has no confirmed meaning, so it is not shown.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Everyday,
    Beach,
    Sport,
    Street,
    Crews,
    Work,
    Unnamed,
}
impl Kind {
    pub(super) const ALL: [Self; 7] = [Self::Everyday, Self::Beach, Self::Sport, Self::Street, Self::Crews, Self::Work, Self::Unnamed];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Everyday => "Everyday",
            Self::Beach => "Beach and water",
            Self::Sport => "Sport",
            Self::Street => "Street",
            Self::Crews => "Crews",
            Self::Work => "Jobs and uniforms",
            Self::Unnamed => "Unnamed",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Age {
    Young,
    Middle,
    Older,
}
impl Age {
    pub(super) const ALL: [Self; 3] = [Self::Young, Self::Middle, Self::Older];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Young => "Young",
            Self::Middle => "Middle-aged",
            Self::Older => "Older",
        }
    }
}

fn title(code: &str) -> String {
    match code {
        "activewear" => "Workout clothes",
        "alderneyjoes" => "Alderney Joe\u{2019}s",
        "cashcity" => "Cash City",
        "css_ufoara_m" => "Ufoara",
        "coastguard" => "Coast guard",
        "dockworker" => "Dock worker",
        "emt" => "EMT",
        "fap" => "FAP",
        "fastfoodmarbles" => "Marbles fast food",
        "frankswaffles" => "Frank\u{2019}s Waffles",
        "genpop" => "Passer-by",
        "hiphop" => "Hip-hop",
        "koltandassoc" => "Kolt and Assoc",
        "medicalstaff" => "Medical staff",
        "mudpark" => "Mud park",
        "parkranger" => "Park ranger",
        "prison_guard" => "Prison guard",
        "rydemedriver" => "Ryde Me driver",
        "san4san" => "San4San",
        "scooterbros" => "Scooter Bros",
        "scubadiving" => "Scuba diver",
        "securityguard" => "Security guard",
        "shopping" => "Shopper",
        "tacobomb" => "Taco Bomb",
        "taxidriver" => "Taxi driver",
        "trailerpark" => "Trailer park",
        "urbanredneck" => "Urban redneck",
        _ => {
            let mut s = code.replace('_', " ");
            if let Some(first) = s.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            return s;
        }
    }
    .into()
}

/// Name without a number, type and age. Models that share a name are numbered by the caller.
pub(super) fn describe(model: &str, man: bool) -> (String, Kind, Option<Age>) {
    let who = if man { "man" } else { "woman" };
    if let Some(code) = model.strip_prefix("npc_") {
        return (format!("Unnamed {who}, {}", code.to_uppercase()), Kind::Unnamed, None);
    }
    let mut parts: Vec<&str> = model.split('_').collect();
    if parts.len() > 4 && parts.last().is_some_and(|p| p.bytes().all(|b| b.is_ascii_digit())) {
        parts.pop();
    }
    let [group @ ("a" | "g" | "s" | "u"), "m" | "f", years @ ("x" | "y" | "m" | "o"), rest @ ..] = parts.as_slice() else {
        return (format!("{}, {who}", title(model)), Kind::Unnamed, None);
    };
    let age = match *years {
        "y" => Some(Age::Young),
        "m" => Some(Age::Middle),
        "o" => Some(Age::Older),
        _ => None,
    };
    let rest = rest.strip_prefix(&["aa"]).or_else(|| rest.strip_prefix(&["no"])).unwrap_or(rest);
    // Passers-by have four words: type, clothes, build and the unexplained one.
    let (code, clothes, build) = match rest {
        [code, clothes, build, _] if *group == "a" => ((*code).to_owned(), *clothes, *build),
        _ => (rest.join("_"), "", ""),
    };
    let kind = match (*group, code.as_str(), clothes) {
        ("g", ..) => Kind::Crews,
        ("s", ..) | (_, "rydemedriver", _) => Kind::Work,
        (_, "scubadiving", _) | (_, _, "swim") => Kind::Beach,
        (_, "activewear" | "golfer" | "yoga" | "hiker", _) => Kind::Sport,
        (_, "hiphop" | "junkie" | "tweaker" | "vagrant" | "trailerpark" | "urbanredneck" | "mudpark", _) => Kind::Street,
        _ => Kind::Everyday,
    };
    let mut name = format!("{}, {}{who}", title(&code), match age {
        Some(Age::Young) => "young ",
        Some(Age::Middle) => "middle-aged ",
        Some(Age::Older) => "older ",
        None => "",
    });
    match clothes {
        "swim" => name += ", swimwear",
        "nightlife" => name += ", night out",
        _ => {}
    }
    match build {
        "xxl" => name += ", XXL",
        "heavy" => name += ", heavy",
        _ => {}
    }
    (name, kind, age)
}

/// Every word has to match, in any order. "man" does not find "woman".
pub(super) fn matches(name: &str, query: &str) -> bool {
    let name = name.to_lowercase();
    let words = || name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    name.contains(query) && query != "man"
        || query.split_whitespace().all(|q| words().any(|w| w.starts_with(q)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn street_codes_read_as_names() {
        let name = |m, man| describe(m, man).0;
        assert_eq!(name("a_m_o_aa_tourist_swim_mixed_high_00", true), "Tourist, older man, swimwear");
        assert_eq!(name("a_f_x_aa_trailerpark_casual_xxl_low_02", false), "Trailer park, woman, XXL");
        assert_eq!(name("a_m_m_no_flushers_01", true), "Flushers, middle-aged man");
        assert_eq!(name("g_m_m_san4san_11", true), "San4San, middle-aged man");
        assert_eq!(name("s_f_m_prison_guard_00", false), "Prison guard, middle-aged woman");
        assert_eq!(name("s_m_x_aa_securityguard_00", true), "Security guard, man");
        assert_eq!(name("npc_0007f78b", true), "Unnamed man, 0007F78B");
        assert_eq!(describe("a_m_o_aa_tourist_swim_mixed_high_00", true).1, Kind::Beach);
        assert_eq!(describe("u_m_y_strano_01", true).2, Some(Age::Young));
    }
    #[test]
    fn search_takes_words_in_any_order() {
        let name = "Tourist, older man, swimwear 3";
        assert!(matches(name, "older tourist") && matches(name, "swim man") && matches(name, "tourist, older"));
        assert!(!matches("Tourist, older woman", "older man") && !matches("Tourist, woman", "man"));
        assert!(!matches(name, "young tourist"));
    }
}
