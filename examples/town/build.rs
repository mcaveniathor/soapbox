//! Puts what the game needs next to the program: Steam's library, licenses,
//! and whatever is added here with `.with("file or folder")`, such as
//! `.with("assets")`. The packaging scripts ship the same files.

fn main() {
    soapbox_build::Files::new().copy();
}
