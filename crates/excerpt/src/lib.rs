#![no_std]

extern crate alloc;

pub mod guard;
pub mod item;
pub mod language;
pub mod place;
pub mod query;
pub mod report;
pub mod select;
pub mod show;
pub mod uses;

#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct Readme;
