//! Physics with [Avian](https://docs.rs/avian3d), set up for playing alone
//! and together, and shots that hit what the shooter saw: at once with `Shots`,
//! or after a flight with `Projectiles`.
//!
//! `physics-2d` and `physics-3d` each have a module here with the same names
//! in it. Enable one dimension to import its physics types from Soapbox's
//! prelude. With both enabled only 3D runs, and neither set of physics types
//! is in the prelude. Import from `soapbox::physics::d3` and `d3::avian` directly.
//!
//! In a game with multiplayer, [`Position`](d3::avian::prelude::Position) and
//! `Rotation` are what physics uses and what is sent, and `Transform` only
//! shows them. Move bodies by position, rotation or velocity. An entity without
//! a `RigidBody` does not replicate its `Position` automatically.
//!
//! What a player owns is simulated by their own copy too, so it feels
//! immediate. Everything else only shows where the copy in charge says it is:
//! give it a `Collider` there so it can be hit and bumped into, but no
//! `RigidBody`.
#![cfg_attr(not(feature = "physics-3d"), allow(rustdoc::broken_intra_doc_links))]
// The two versions are the same code, compiled against two libraries.
#![allow(clippy::duplicate_mod)]

#[cfg(feature = "physics-2d")]
pub mod d2;

#[cfg(feature = "physics-3d")]
pub mod d3;
