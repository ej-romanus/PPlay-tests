//! What someone hears who doesn't see the screen.

use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role { Button, Link, Heading, Image, Toggle, Slider, Field, Tab, List, Menu, Dialog, Progress }

/// One element can have several of these around it; the outer ones win.
#[derive(Clone, Default)]
pub struct Says {
    pub label: Option<Rc<str>>,
    pub value: Option<Rc<str>>,
    pub hint: Option<Rc<str>>,
    pub role: Option<Role>,
    pub is_selected: Option<bool>,
    /// Nobody hears of it.
    pub is_hidden: bool,
    /// One thing, rather than its parts. Swift's `.accessibilityElement(children: .ignore)`, or `.combine` when it has no label.
    pub is_whole: bool,
    /// Other things that can be done with it.
    pub actions: Rc<[(Rc<str>, Rc<dyn Fn()>)]>,
    /// One step more, or one less, for something like a slider.
    pub adjusts: Option<Rc<dyn Fn(bool)>>,
    /// Found before others with a lower one.
    pub priority: f64,
}
