//! Read a glass profile by field, never by position in the donor's parts list.
use super::*;

// Only the same saved vehicle can supply evidence that a later film was
// added to a record without panes. This is never a universal "clear" preset.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Original {
    identity: (u64, u32, u32),
    words: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::garage::equipment) struct SavedGlass {
    model: u32,
    fields: Vec<u32>,
    neighbors: Vec<u32>,
    purchase: Option<u32>,
    original: Option<Original>,
}

fn compatible_neighbors(words: &[u32]) -> bool {
    !words.contains(&0x59ac1fd7)
        && !words.contains(&0xb370d8b2)
        && (!words.contains(&0x2b1c3691)
            || (police_glass(words) && words.iter().filter(|w| RELATED.contains(w)).count() == 3))
}

fn can_start(model: u32, words: &[u32]) -> bool {
    compatible_neighbors(words)
        && film::direct(words).is_none()
        && manufacturer::film_base(words, model).is_some()
}

fn before_addition(original: &[u32], now: &[u32]) -> Option<Vec<u32>> {
    // Diamond Jubilee retains an adjacent neutral pair without any panes.
    // A single film occupies the pair's position, while a layered film
    // changes the existing pair and adds three panes separately.
    if let [None, None, None, Some(a), Some(b)] = indices(original).ok()? {
        if a.abs_diff(b) != 1 || [original[a], original[b]] != PAIRS[0] {
            return None;
        }
        let pair = &original[a.min(b)..=a.max(b)];
        if let Some(p) = film::direct(now) {
            let at = now.iter().position(|w| *w == p.model)?;
            let mut back = now.to_vec();
            back.splice(at..=at, pair.iter().copied());
            return Some(back);
        }
        let [Some(x), Some(y), Some(z), Some(d), Some(e)] = indices(now).ok()? else {
            return None;
        };
        let mut back = now.to_vec();
        [back[d], back[e]] = PAIRS[0];
        let mut panes = [x, y, z];
        panes.sort_unstable();
        for i in panes.into_iter().rev() {
            back.remove(i);
        }
        return Some(back);
    }
    paint_context(now)
}

impl SavedGlass {
    // Use a target-model layout to establish the order. Donor words provide
    // values only. Replaying the same layouts also proves a reversible removal.
    fn candidates<'a>(&'a self, base: &'a [u32]) -> impl Iterator<Item = Vec<u32>> + 'a {
        let main = manufacturer::film_base(base, self.model).map(|(w, _)| w);
        let other = film::pane_options(base, self.model, &[])
            .iter()
            .filter_map(move |s| s.assemble(base, self.model, &[]).ok());
        main.into_iter().chain(other).filter_map(move |mut w| {
            if !w.starts_with(base) {
                return None;
            }
            let layout = w.clone();
            if let Some(p) = film::direct(&self.fields) {
                w = manufacturer::compact_film(&w, self.model, p.model).ok()?;
            } else {
                if group_sites(&w).ok()?.len() != self.fields.len() {
                    return None;
                }
                copy_factory_layers(&mut w, &self.fields).ok()?;
            }
            if w.len() > 65535 || before_addition(base, &w).as_deref() != Some(base) {
                return None;
            }
            if paint_context(&layout)? != paint_context(&w)?
                || Self::parse(self.model, &w, self.purchase.as_slice()).as_ref() != Some(self)
            {
                return None;
            }
            Some(w)
        })
    }

    fn fit_missing(&self, base: &[u32]) -> Result<Vec<u32>, String> {
        self.candidates(base)
            .next()
            .ok_or_else(|| "No matching same-model glass layout. Try a different reference.".into())
    }

    pub(in crate::garage::equipment) fn purchase_change(&self, links: &[u32]) -> &'static str {
        match (links.first().copied(), self.purchase) {
            (a, b) if a == b => "The tint purchase stays unchanged.",
            (_, None) => "This removes the current tint purchase.",
            (None, Some(_)) => "This restores the saved tint purchase.",
            _ => "This replaces the current tint purchase.",
        }
    }
    fn parse(model: u32, words: &[u32], links: &[u32]) -> Option<Self> {
        let sites = group_sites(words).ok()?;
        if !compatible_neighbors(words) {
            return None;
        }
        let purchase = film::previous(links).ok()?;
        let fields = if let Some(p) = film::direct(words) {
            if !sites.is_empty()
                || paint_context(words).is_none()
                || purchase.is_some_and(|id| id != p.id)
            {
                return None;
            }
            vec![p.model]
        } else {
            if !matches!(sites.len(), 3 | 5)
                || (purchase.is_some() && linked_source(words, links) != purchase)
            {
                return None;
            }
            sites.iter().map(|&i| words[i]).collect()
        };
        let neighbors = words
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| {
                (!sites.contains(&i)
                    && (RELATED.contains(&id) || PAIRS.iter().any(|p| p.contains(&id))))
                .then_some(id)
            })
            .collect();
        Some(Self {
            model,
            fields,
            neighbors,
            purchase,
            original: None,
        })
    }

    pub(in crate::garage::equipment) fn read(v: &Vehicle) -> Option<Self> {
        if !v.appearance_editable() {
            return None;
        }
        let model = v.model?;
        let links = v.appearance.get(shop::TINT)?;
        if let Some(g) = Self::parse(model, &v.words, links) {
            return Some(g);
        }
        if !links.is_empty() || !can_start(model, &v.words) {
            return None;
        }
        Some(Self {
            model,
            fields: Vec::new(),
            neighbors: Vec::new(),
            purchase: None,
            original: Some(Original {
                identity: (v.guid, v.key, v.serial),
                words: v.words.clone(),
            }),
        })
    }

    pub(in crate::garage::equipment) fn is_original(&self) -> bool {
        self.original.is_some()
    }

    pub(in crate::garage::equipment) fn label(&self) -> String {
        if self.is_original() {
            return "Original setup  ·  No saved tint".into();
        }
        if let Some(p) = film::direct(&self.fields) {
            return format!(
                "{}  ·  {}",
                p.name,
                if self.purchase.is_some() {
                    "Saved purchase"
                } else {
                    "Preset only"
                }
            );
        }
        let pair = match self.fields.get(3) {
            None => "Three panes",
            Some(&id) if id == PAIRS[0][0] => "Standard pair",
            _ => "Color pair",
        };
        let shop = self
            .purchase
            .and_then(|id| shop::find(shop::TINT, id))
            .map_or("No tint purchase", |p| p.name);
        format!("{pair}  ·  {shop}")
    }

    fn shades(&self) -> Option<[u32; 3]> {
        if self.is_original() {return None;}
        let panes = if let Some(p) = film::direct(&self.fields) {
            pane_words(&linked(p.id)?.0).ok()?
        } else {
            pane_words(&self.fields).ok()?
        };
        Some([panes[0]?, panes[1]?, panes[2]?])
    }

    pub(in crate::garage::equipment) fn shade_labels(&self) -> Option<[String; 3]> {
        Some(self.shades()?.map(displayed_shade))
    }

    pub(in crate::garage::equipment) fn photo(&self, ui: &mut egui::Ui, pane: usize) {
        if let Some(shades) = self.shades() {
            let width = ui.available_width().min(320.);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, (width*0.48).min(125.)),egui::Sense::hover());
            mixer::paint_pane(ui, rect, shades[pane], false);
        }
    }

    pub(in crate::garage::equipment) fn changes_purchase(&self, links: &[u32]) -> bool {
        self.purchase.as_slice() != links
    }

    pub(in crate::garage::equipment) fn show(&self, ui: &mut egui::Ui) {
        if let Some([front,rear,_]) = self.shade_labels() {
            ui.colored_label(ICE, format!("Front  {front}      Rear  {rear}"));
        } else if self.is_original() {
            ui.label("Original glass without added tint");
        } else {
            ui.label(self.label());
        }
    }

    fn replace(&self, words: &[u32], links: &[u32]) -> Result<Vec<u32>, String> {
        let prev = film::previous(links)?;
        if !compatible_neighbors(words) || self.original.is_some() {
            return Err(LAYOUT.into());
        }
        if film::direct(words).is_some_and(|p| prev.is_some_and(|id| id != p.id)) {
            return Err("The compact film conflicts with the saved purchase.".into());
        }
        if can_start(self.model, words) {
            if prev.is_some() {
                return Err("Resolve the existing tint purchase first.".into());
            }
            return self.fit_missing(words);
        }
        if let Some(film) = film::direct(&self.fields) {
            let next = if film::direct(words).is_some_and(|p| p.id == film.id) {
                words.to_vec()
            } else {
                manufacturer::compact_film(words, self.model, film.model)?
            };
            return self.check(words, prev, next);
        }
        let mut next = if film::direct(words).is_some() {
            expanded_mix_base(words, self.model, links)?.0
        } else {
            words.to_vec()
        };
        let target = Self::parse(self.model, &next, &[])
            .ok_or("This vehicle needs three recognized panes and an unmixed profile.")?;
        if self.fields.len() != target.fields.len() || self.neighbors != target.neighbors {
            return Err("The saved glass layout differs from this vehicle’s.".into());
        }
        copy_factory_layers(&mut next, &self.fields)?;
        self.check(words, prev, next)
    }

    fn check(&self, words: &[u32], prev: Option<u32>, next: Vec<u32>) -> Result<Vec<u32>, String> {
        if words == next && prev == self.purchase {
            return Err("Tint and purchase already match.".into());
        }
        if Self::parse(self.model, &next, self.purchase.as_slice()).as_ref() != Some(self)
            || paint_context(words).ok_or(LAYOUT)? != paint_context(&next).ok_or(LAYOUT)?
        {
            return Err("Could not isolate the glass changes.".into());
        }
        Ok(next)
    }

    // Copy the values of an existing, matching set of fields. Never carry a donor's
    // purchase, layout, compact preset or evidence of missing glass to another model.
    fn sample(&self, target: &Self) -> Option<Self> {
        if self.model == target.model || self.original.is_some() || target.original.is_some()
            || !matches!(self.fields.len(), 3 | 5) || self.fields.len() != target.fields.len()
            || self.fields == target.fields {
            return None;
        }
        // C and D are independent of the pane addresses. The Dolce Vita RSX, for
        // example, carries a different D from the ordinary Itali RSX. Never copy
        // either, and keep alternate/police fields and neutral singletons guarded.
        let fixed = |n: &u32| !matches!(*n, 0x689dbdba | 0x83f17461 | 0xfcdfaa9c | 0x082dc138 | 0xde6c6db6);
        if self.neighbors.iter().copied().filter(fixed).ne(target.neighbors.iter().copied().filter(fixed)) {
            return None;
        }
        Some(Self {
            model: target.model,
            fields: self.fields.clone(),
            neighbors: target.neighbors.clone(),
            purchase: None,
            original: None,
        })
    }

    pub(in crate::garage::equipment) fn for_vehicle(&self, v: &Vehicle) -> Option<Self> {
        if v.model == Some(self.model) {
            return Some(self.clone());
        }
        self.sample(&Self::read(v)?)
    }

    pub(in crate::garage::equipment) fn select_panes(&self, v: &Vehicle, mask: u8) -> Option<Self> {
        let source = self.for_vehicle(v)?;
        if mask == 0 { return Some(source); } // Existing full-profile operation.
        if mask > 7 || !matches!(source.fields.len(), 3 | 5) { return None; }
        let current = Self::read(v)?;
        if current.fields.len() != source.fields.len() || current.neighbors != source.neighbors {
            return None;
        }
        let mut choices = [None; 3];
        for (i, choice) in choices.iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                if current.fields[i] == source.fields[i] { return None; }
                *choice = Some(source.fields[i]);
            }
        }
        let words = change(&v.words, Pick::Mix(choices)).ok()?;
        let result = Self::parse(current.model, &words, &[])?;
        // Require the ordinary writer to produce exactly the same change as the
        // channel-only operation, including all unselected fields and neighbors.
        (result.plan(v).ok()? == words).then_some(result)
    }

    pub(in crate::garage::equipment) fn plan(&self, v: &Vehicle) -> Result<Vec<u32>, String> {
        if !v.appearance_editable() || v.model != Some(self.model) {
            return Err("Glass recovery needs the same vehicle model.".into());
        }
        if let Some(origin) = &self.original {
            if origin.identity != (v.guid, v.key, v.serial) {
                return Err("Only the original vehicle can restore this setup.".into());
            }
            let current = Self::read(v).ok_or("The fitted tint conflicts with this reference.")?;
            if current.is_original() {
                return Err("No added tint to remove.".into());
            }
            let base = before_addition(&origin.words, &v.words).ok_or(LAYOUT)?;
            if !manufacturer::same_except_respray(&origin.words, &base)
                || !can_start(self.model, &base)
                || !current.candidates(&base).any(|words| words == v.words)
            {
                return Err(
                    "The original vehicle and added tint could not be matched exactly.".into(),
                );
            }
            return Ok(base);
        }
        self.replace(&v.words, v.appearance.get(shop::TINT).ok_or(LAYOUT)?)
    }

    pub(in crate::garage::equipment) fn apply(
        &self,
        save: &mut Save,
        v: &Vehicle,
    ) -> Result<(), String> {
        let next = self.plan(v)?;
        let clear = self.purchase.is_none() && !v.appearance[shop::TINT].is_empty();
        mixer::write_verified(save, v, &next, clear, self.purchase)
    }
}

#[cfg(test)]
#[path = "garage_glass_gaps.rs"]
mod gaps;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glass_cross_model_accepts_only_different_matching_panes() {
        let mut donor = SavedGlass::parse(1, &linked(COLORS[1].1).unwrap().0, &[COLORS[1].1]).unwrap();
        let mut target = SavedGlass::parse(2, &linked(COLORS[0].1).unwrap().0, &[COLORS[0].1]).unwrap();
        let sample = donor.sample(&target).unwrap();
        assert_eq!(sample.model, 2);
        assert_eq!(sample.fields, donor.fields);
        assert!(sample.purchase.is_none());
        assert!(sample.sample(&donor).is_none());
        donor.neighbors.push(0xde6c6db6);
        target.neighbors.push(0x082dc138);
        assert_eq!(donor.sample(&target).unwrap().neighbors, vec![0x082dc138]);
        target.neighbors.push(RELATED[0]);
        assert!(donor.sample(&target).is_none());
        target.neighbors.clear();
        target.fields.truncate(3);
        assert!(donor.sample(&target).is_none());
        donor.fields.truncate(3);
        assert!(donor.sample(&target).is_some());
        target.fields.truncate(1);
        donor.fields.truncate(1);
        assert!(donor.sample(&target).is_none());
    }

    #[test]
    fn glass_saved_roles_and_conflicts() {
        let model = game_hash("italirsx");
        let id = COLORS[1].1;
        let mut donor = linked(id).unwrap().0.to_vec();
        donor.swap(1, 4);
        let glass = SavedGlass::parse(model, &donor, &[id]).unwrap();
        let mut dst = linked(COLORS[0].1).unwrap().0.to_vec();
        dst.insert(2, 0xdeadbeef);
        let next = glass.replace(&dst, &[COLORS[0].1]).unwrap();
        assert_eq!(next[2], 0xdeadbeef);
        assert_eq!(SavedGlass::parse(model, &next, &[id]), Some(glass.clone()));
        assert!(glass.replace(&next, &[id]).is_err());
        assert!(glass.replace(&next, &[id, id]).is_err());
        assert!(SavedGlass::parse(model, &donor, &[COLORS[0].1]).is_none());
        let mut partial = next.clone();
        partial.pop();
        assert!(glass.replace(&partial, &[]).is_err());
        let mut foreign = next.clone();
        foreign.push(RELATED[0]);
        assert!(glass.replace(&foreign, &[]).is_err());
        let bare = SavedGlass::parse(model, &next, &[]).unwrap();
        assert_eq!(bare.replace(&next, &[id]).unwrap(), next);
        let three = SavedGlass::parse(model, &next[..4], &[]).unwrap();
        assert!(three.replace(&dst, &[]).is_err());
        assert_eq!(three.replace(&dst[..4], &[]).unwrap(), next[..4]);
    }
}
