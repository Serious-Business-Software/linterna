//! Names and scores from the player's platform are text for the screen: a game that draws its own asks `DrawCtx`,
//! which knows them only while a host has them.

use game::progress::DrawCtx;
use game::signal::ServiceText;
use game::social;

struct Board;

impl ServiceText for Board {
    fn text(&self, key: &str, id: u32) -> Option<String> {
        (id < 2).then(|| format!("{key}/{id}"))
    }
}

#[test]
fn a_list_is_filled_in_on_the_screen() {
    let live = DrawCtx {
        services: Some(&Board),
        ..DrawCtx::plain()
    };
    let row = |on: &DrawCtx, row| {
        let parts = [
            social::row_rank(row),
            social::row_name(row),
            social::row_score(row),
        ];
        parts.map(|part| on.service_text(&part))
    };
    let first = [
        "social.row.rank/1",
        "social.row.name/1",
        "social.row.score/1",
    ];
    assert_eq!(row(&live, 1), first);
    assert_eq!(row(&live, 2), ["", "", ""], "no such row");
    assert_eq!(live.service_text(&social::player_name()), "social.name/0");
    assert_eq!(row(&DrawCtx::plain(), 1), ["2", "Player 2", "1,000"]);
}
