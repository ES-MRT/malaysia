use std::cell::RefCell;
use std::rc::Rc;

use bk::choices::RadioGroup;
use bk::menu::MenuIcon;
use bk::prelude::*;
use malaysia_design::PRINT_NUMBER_WIDTH;

fn use_answer<T: Copy + PartialEq + 'static>(value: T, changed: &Callback<T, ()>) -> State<T> {
    let mut last = use_state(|| value);
    let mut shown = use_state(|| value);
    let latest = use_hook(|| Rc::new(RefCell::new(changed.clone())));
    latest.replace(changed.clone());
    if *last.peek() != value {
        last.set(value);
        shown.set(value);
    }
    use_side_effect(move || {
        let wanted = *shown.read();
        let known = *last.peek();
        if wanted != known {
            shown.set(known);
            let changed = latest.borrow().clone();
            changed.call(wanted);
        }
    });
    shown
}

#[derive(PartialEq)]
pub struct Choice {
    pub label: &'static str,
    pub icon: Option<Symbol>,
    pub names: Vec<String>,
    pub actions: Vec<&'static str>,
    pub chosen: usize,
    pub choose: Callback<usize, ()>,
}

impl Component for Choice {
    fn render(&self) -> impl IntoElement {
        let chosen = use_answer(self.chosen, &self.choose);
        let popup = PopUpButton::new(self.label, chosen);
        let popup = self
            .names
            .iter()
            .fold(popup, |popup, name| match self.icon {
                Some(icon) => popup.icon_item(name.clone(), MenuIcon::System(icon)),
                None => popup.item(name.clone()),
            });
        match self.actions.is_empty() {
            true => popup,
            false => self
                .actions
                .iter()
                .fold(popup.separator(), |popup, action| popup.item(*action)),
        }
    }
}

#[derive(PartialEq)]
pub struct Toggle {
    pub label: &'static str,
    pub on: bool,
    pub turn: Callback<bool, ()>,
}

impl Component for Toggle {
    fn render(&self) -> impl IntoElement {
        Switch::new(self.label, use_answer(self.on, &self.turn)).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
pub struct Number {
    pub label: &'static str,
    pub value: usize,
    pub most: usize,
    pub set: Callback<usize, ()>,
}

impl Component for Number {
    fn render(&self) -> impl IntoElement {
        let set = self.set.clone();
        let changed = Callback::new(move |value: f64| set.call(value as usize));
        NumberField::new(self.label, use_answer(self.value as f64, &changed))
            .range(1.0..=self.most as f64)
            .width(Size::px(PRINT_NUMBER_WIDTH))
    }
}

#[derive(PartialEq)]
pub struct Radio {
    pub label: String,
    pub on: bool,
    pub choose: Callback<usize, ()>,
}

impl Component for Radio {
    fn render(&self) -> impl IntoElement {
        let chosen = use_answer(usize::from(!self.on), &self.choose);
        RadioGroup::new(self.label.clone(), chosen).option(self.label.clone())
    }
}

#[derive(PartialEq)]
pub struct Radios {
    pub label: &'static str,
    pub names: [&'static str; 2],
    pub chosen: usize,
    pub choose: Callback<usize, ()>,
}

impl Component for Radios {
    fn render(&self) -> impl IntoElement {
        let chosen = use_answer(self.chosen, &self.choose);
        let group =
            RadioGroup::new(self.label, chosen).style(|style: RadioGroupStyle| RadioGroupStyle {
                axis: Axis::Horizontal,
                spacing: SPACE_2,
                ..style
            });
        self.names
            .iter()
            .fold(group, |group, name| group.option(*name))
    }
}
