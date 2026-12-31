use serde::{Deserialize, Serialize};
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AskSlot;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Slot(usize);

#[derive(Resource, Default)]
struct Replies(Vec<usize>);

fn answer(mut requests: MessageReader<FromPlayer<AskSlot>>, players: Query<&Player>, mut commands: Commands) {
    for request in requests.read() {
        if let Ok(player) = players.get(request.player) {
            commands.send_to(To::Player(request.player), Slot(player.slot));
        }
    }
}

fn rules(app: &mut App) {
    app.add_player_message::<AskSlot>()
        .add_server_message::<Slot>()
        .init_resource::<Replies>()
        .add_systems(Update, answer.run_if(in_charge))
        .add_systems(Update, |mut inbox: MessageReader<FromServer<Slot>>, mut replies: ResMut<Replies>| {
            for reply in inbox.read() {
                let Slot(slot) = reply.0;
                replies.0.push(slot);
            }
        });
}

fn main() {
    let mut game = Playtest::online(2, || Game::new("slots", "Slots", "1").max_players(2), rules);
    game.start();
    let guest = game[1].world_mut();
    guest.commands().send_to_server(AskSlot);
    guest.flush();
    game.until("guest gets its slot", 5.0, |copies| !copies[1].world().resource::<Replies>().0.is_empty());
    assert_eq!(game[1].world().resource::<Replies>().0, [1]);
    assert!(game[0].world().resource::<Replies>().0.is_empty());
}
