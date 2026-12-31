use soapbox::prelude::*;

fn main() -> AppExit {
    Game::new("arena_test", "Arena Test", "1").build_dedicated().add_systems(FixedUpdate, stop_after_round).run()
}

fn stop_after_round(screen: Res<State<Screen>>, mut ticks: Local<u32>, mut exit: MessageWriter<AppExit>) {
    assert_eq!(*screen.get(), Screen::Playing);
    *ticks += 1;
    if *ticks == 8 {
        exit.write(AppExit::Success);
    }
}
