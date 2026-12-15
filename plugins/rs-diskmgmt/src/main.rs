#![windows_subsystem = "windows"]
//! rs-diskmgmt: the disks' layout and the rules every change passes; the window comes next.
#![allow(dead_code)]
#[macro_use]
extern crate winrust_common;

mod cmdline;
mod jobs;
mod layout;
mod ops;
mod real;
mod reader;
mod rules;
mod size;
mod store;
mod system;
mod wmi;

fn main() {}
