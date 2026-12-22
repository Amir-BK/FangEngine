// The pictures of skyhop, written as rows of characters, one character a pixel; '.' is clear.

use rattlib::{App, Color, ImageId};

pub struct Art {
    pub stand: ImageId,
    pub walk: [ImageId; 2],
    pub jump: ImageId,
    pub grass: ImageId,
    pub earth: ImageId,
    pub plank: ImageId,
    pub spikes: ImageId,
    pub coin: [ImageId; 3], // face, half turned, edge
    pub slime: [ImageId; 2],
    pub flat: ImageId,
    pub flag: [ImageId; 2],
    pub heart: ImageId,
    pub cloud: ImageId,
    pub hill: ImageId,
}

const INK: Color = Color { r: 35, g: 30, b: 50 };

fn hero(app: &mut App, rows: &[&str]) -> ImageId {
    app.image_text(
        rows,
        &[
            ('k', INK),
            ('t', Color::rgb(60, 190, 180)), // the hood with two ears
            ('T', Color::rgb(35, 130, 135)),
            ('s', Color::rgb(250, 215, 175)),
            ('o', Color::rgb(245, 140, 45)), // the scarf
            ('g', Color::rgb(95, 100, 135)),
            ('G', Color::rgb(65, 65, 95)),
            ('n', Color::rgb(125, 75, 45)),
        ],
    )
}

fn ground(app: &mut App, rows: &[&str]) -> ImageId {
    app.image_text(
        rows,
        &[
            ('G', Color::rgb(115, 215, 80)),
            ('g', Color::rgb(60, 160, 65)),
            ('h', Color::rgb(40, 115, 55)),
            ('n', Color::rgb(150, 95, 55)),
            ('N', Color::rgb(120, 70, 45)),
            ('m', Color::rgb(90, 52, 40)),
            ('p', Color::rgb(190, 140, 95)),
            ('k', INK),
            ('w', Color::rgb(215, 165, 95)),
            ('W', Color::rgb(245, 205, 130)),
            ('d', Color::rgb(160, 110, 60)),
            ('s', Color::rgb(235, 240, 250)),
            ('S', Color::rgb(150, 160, 185)),
        ],
    )
}

fn coin(app: &mut App, rows: &[&str]) -> ImageId {
    app.image_text(rows, &[('k', Color::rgb(150, 90, 20)), ('y', Color::rgb(255, 205, 40)), ('Y', Color::rgb(255, 245, 160)), ('o', Color::rgb(225, 150, 25))])
}

fn slime(app: &mut App, rows: &[&str]) -> ImageId {
    app.image_text(
        rows,
        &[('k', INK), ('v', Color::rgb(175, 95, 215)), ('V', Color::rgb(215, 150, 245)), ('d', Color::rgb(125, 60, 165)), ('w', Color::WHITE)],
    )
}

fn flag(app: &mut App, rows: &[&str]) -> ImageId {
    app.image_text(
        rows,
        &[('k', INK), ('r', Color::rgb(235, 60, 60)), ('R', Color::rgb(175, 35, 50)), ('y', Color::rgb(255, 220, 60)), ('p', Color::rgb(215, 215, 225))],
    )
}

pub fn make(app: &mut App) -> Art {
    let stand = hero(
        app,
        &[
            "................",
            "...kk....kk.....",
            "...ktk..ktk.....",
            "...kttkkttk.....",
            "..kttttttttk....",
            "..kttsssssstk...",
            "..kttssksksk....",
            "..kttssksksk....",
            "..kTtsssssstk...",
            "...kTTtttttk....",
            "..koooooooook...",
            ".kookggggggk....",
            "..kk.kggggsk....",
            ".....kGGGGk.....",
            ".....kGkkGk.....",
            "....knnkknnk....",
        ],
    );
    let walk0 = hero(
        app,
        &[
            "...kk....kk.....",
            "...ktk..ktk.....",
            "...kttkkttk.....",
            "..kttttttttk....",
            "..kttsssssstk...",
            "..kttssksksk....",
            "..kttssksksk....",
            "..kTtsssssstk...",
            "...kTTtttttk....",
            "..koooooooook...",
            "kookkggggggsk...",
            ".kk.kggggggkk...",
            "....kGGGGGGk....",
            "...kGGkkkGGk....",
            "..knnk...knnk...",
            "..kkkk...kkkk...",
        ],
    );
    let walk1 = hero(
        app,
        &[
            "................",
            "...kk....kk.....",
            "...ktk..ktk.....",
            "...kttkkttk.....",
            "..kttttttttk....",
            "..kttsssssstk...",
            "..kttssksksk....",
            "..kttssksksk....",
            "..kTtsssssstk...",
            "...kTTtttttk....",
            "..koooooooook...",
            ".kookgggggk.....",
            "..kk.ksgggk.....",
            ".....kGGGk......",
            ".....kGGGk......",
            ".....knnnnk.....",
        ],
    );
    let jump = hero(
        app,
        &[
            "...kk....kk.....",
            "...ktk..ktk.....",
            "...kttkkttk..kk.",
            "..kttttttttkksk.",
            "..kttsssssstkgk.",
            "..kttssksksskgk.",
            "..kttssksksskgk.",
            "..kTtsssssstggk.",
            "...kTTttttttgk..",
            "kk.koooooooook..",
            "kookkgggggggk...",
            ".kkkgggggggk....",
            "...kGGGGGGGk....",
            "..knGGkkkkGGk...",
            "..knnk....knnk..",
            "...kk......kkk..",
        ],
    );
    let grass = ground(
        app,
        &[
            "GGGGGGGGGGGGGGGG",
            "GGGGgGGGGGGGgGGG",
            "gGggggGgGGgggggG",
            "ggghggggggghgggg",
            "hnhhhnhhhnhhhnhh",
            "nnnhnnnnhnnnnhnn",
            "nnnnnnnnnnnnnnnn",
            "nnppnnnnnnNNnnnn",
            "nnpmnnnnnnnmnnnn",
            "nnnnnnNNnnnnnnnn",
            "nnnnnnnmnnnnppnn",
            "NnnnnnnnnnnnpmnN",
            "NNNnnnnnNNnnnnNN",
            "NNNNNNNNNNNNNNNN",
            "mNNNmNNNNmNNNNNm",
            "mmmmmmmmmmmmmmmm",
        ],
    );
    let earth = ground(
        app,
        &[
            "NNNNNNNNNNNNNNNN",
            "NNNNNNNNNmNNNNNN",
            "NNnnNNNNNNNNNNNN",
            "NNnmNNNNNNNNNNNN",
            "NNNNNNNNNNNNNNNN",
            "NNNNNNNNNNNnnNNN",
            "NNNNNmNNNNNnmNNN",
            "NNNNNNNNNNNNNNNN",
            "NNNNNNNNNNNNNNNN",
            "NmNNNNNNnnNNNNNN",
            "NNNNNNNNnmNNNNNN",
            "NNNNNNNNNNNNNNmN",
            "NNNnnNNNNNNNNNNN",
            "NNNnmNNNNNNNNNNN",
            "NNNNNNNNNNmNNNNN",
            "NNNNNNNNNNNNNNNN",
        ],
    );
    let plank = ground(
        app,
        &[
            "kkkkkkkkkkkkkkkk",
            "WWWWWWWkWWWWWWWW",
            "wwwwwwwkwwwwwwww",
            "wSwwddwkwSwwwwww",
            "wwwwwwwkwwwddwww",
            "dddddddkdddddddd",
            "kkkkkkkkkkkkkkkk",
            "..kdk......kdk..",
            "...k........k...",
        ],
    );
    let spikes = ground(
        app,
        &[
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "...k.......k....",
            "..ksk.....ksk...",
            "..ksSk....ksSk..",
            ".kssSk...kssSk..",
            ".kssSSk..kssSSk.",
            "ksssSSk.ksssSSk.",
            "ksssSSSkksssSSSk",
            "kkkkkkkkkkkkkkkk",
        ],
    );
    let face = coin(
        app,
        &[
            "................",
            "................",
            "................",
            ".....kkkkkk.....",
            "....kyyyyyyk....",
            "...kyYYyyyyyk...",
            "...kyYyooyyok...",
            "...kyYyokYyok...",
            "...kyyyokYyok...",
            "...kyyyokYyok...",
            "...kyyyooyyok...",
            "...kyyyyyyook...",
            "....kyoooook....",
            ".....kkkkkk.....",
        ],
    );
    let half = coin(
        app,
        &[
            "................",
            "................",
            "................",
            "......kkkk......",
            ".....kyyyyk.....",
            "....kyYyyyyk....",
            "....kyYyoyok....",
            "....kyYokyok....",
            "....kyyokyok....",
            "....kyyokyok....",
            "....kyyyoyok....",
            "....kyyyyook....",
            ".....kooook.....",
            "......kkkk......",
        ],
    );
    let edge = coin(
        app,
        &[
            "................",
            "................",
            "................",
            ".......kk.......",
            "......kyok......",
            "......kYok......",
            "......kYok......",
            "......kYok......",
            "......kyok......",
            "......kyok......",
            "......kyok......",
            "......kyok......",
            "......kook......",
            ".......kk.......",
        ],
    );
    let slime0 = slime(
        app,
        &[
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "......kkkk......",
            "....kkVVvvkk....",
            "...kVVvvvvvvk...",
            "..kVwwkvvwwkvk..",
            "..kvwkkvvwkkvk..",
            ".kvvvvvvvvvvvvk.",
            ".kvvvvkkkkvvvvk.",
            ".kdvvvvvvvvvvdk.",
            "..kkkkkkkkkkkk..",
        ],
    );
    let slime1 = slime(
        app,
        &[
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            ".....kkkkkk.....",
            "..kkkVVvvvvkkk..",
            ".kVwwkvvvvwwkvk.",
            ".kvwkkvvvvwkkvk.",
            "kvvvvvkkkkvvvvvk",
            "kddvvvvvvvvvvddk",
            ".kkkkkkkkkkkkkk.",
        ],
    );
    let flat = slime(
        app,
        &[
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "...kkkkkkkkkk...",
            "kkkvkkvvvvkkvkkk",
            "kddddddddddddddk",
        ],
    );
    let flag0 = flag(
        app,
        &[
            "...yy...........",
            "...yy...........",
            "...kprrr........",
            "...kprrrrrr.....",
            "...kprryyrrrrr..",
            "...kpryyyyrrrrr.",
            "...kprryyrrrrr..",
            "...kpRRRrrrr....",
            "...kpRRRR.......",
            "...kp...........",
            "...kp...........",
            "...kp...........",
            "...kp...........",
            "...kp...........",
            "..kkpk..........",
            ".kkkkkk.........",
        ],
    );
    let flag1 = flag(
        app,
        &[
            "...yy...........",
            "...yy...........",
            "...kp...........",
            "...kprrrr.......",
            "...kprrrrrrrr...",
            "...kprryyrrrrrr.",
            "...kpryyyyrrrr..",
            "...kpRryyrr.....",
            "...kpRRRR.......",
            "...kpRR.........",
            "...kp...........",
            "...kp...........",
            "...kp...........",
            "...kp...........",
            "..kkpk..........",
            ".kkkkkk.........",
        ],
    );
    let heart = app.image_text(
        &[".kk.kk.", "krrkrrk", "krwrrrk", "krrrrrk", ".krrrk.", "..krk..", "...k..."],
        &[('k', INK), ('r', Color::rgb(235, 60, 75)), ('w', Color::WHITE)],
    );
    let cloud = app.image_text(
        &[
            "............wwwwww..............",
            "..........wwwwwwwwww............",
            ".....wwwwwwwwwwwwwwww..wwwww....",
            "...wwwwwwwwwwwwwwwwwwwwwwwwwww..",
            "..wwwwwwwwwwwwwwwwwwwwwwwwwwwww.",
            "wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww",
            "swwwwwwwwwwwwwwwwwwwwwwwwwwwwwws",
            ".sssswwwwwsssssswwwwwssssssssss.",
            "....sssss.......sssss...........",
        ],
        &[('w', Color::rgb(245, 250, 255)), ('s', Color::rgb(200, 225, 250))],
    );
    // a hill is easier to work out than to write: half an ellipse with a lighter rim and a few tufts
    let mut pixels: Vec<Option<Color>> = Vec::new();
    for y in 0..48 {
        for x in 0..112 {
            let dx = (x as f32 - 55.5) / 56.0;
            let dy = (48.0 - y as f32) / 48.0;
            let d = dx * dx + dy * dy;
            pixels.push(if d > 1.0 {
                None
            } else if d > 0.88 {
                Some(Color::rgb(120, 200, 150))
            } else if (x * 7 + y * 13) % 97 < 3 {
                Some(Color::rgb(85, 165, 135))
            } else {
                Some(Color::rgb(100, 180, 145))
            });
        }
    }
    let hill = app.image(112, 48, &pixels);
    Art {
        stand: stand,
        walk: [walk0, walk1],
        jump: jump,
        grass: grass,
        earth: earth,
        plank: plank,
        spikes: spikes,
        coin: [face, half, edge],
        slime: [slime0, slime1],
        flat: flat,
        flag: [flag0, flag1],
        heart: heart,
        cloud: cloud,
        hill: hill,
    }
}
