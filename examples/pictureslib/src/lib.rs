// Every picture call of rattlib on two pages, shared by examples/pictures (software) and examples/picturesvk (Vulkan), which the
// check compares pixel for pixel. Page 1 is 2D; space turns to page 2, pictures on 3D shapes.

use rattlib::{cos, sin, vec2, vec3, App, Color, ImageId, Key, MeshId, Vec2, PI};

pub struct Scene {
    bot: ImageId,   // 12 x 12, lopsided, so that a flip or a turn shows
    sheet: ImageId, // four 8 x 8 tiles side by side: grass, bricks, water, crate
    ring: ImageId,  // made from colours, with a hole one can see through
    ground: MeshId, // a floor that repeats the grass tile
    roof: MeshId,
    page: i32,
}

pub fn make(app: &mut App) -> Scene {
    let bot = app.image_text(
        &[
            "...yy.......",
            "....k.......",
            "..kkkkkkk...",
            ".kwwwwwwwk..",
            ".kwbbwbbwk..",
            ".kwbbwbbwk..",
            ".kwwwwwwwkrr",
            "..kkkkkkk.r.",
            "...kgggk.r..",
            "..kkgggkk...",
            "..k.kkk.k...",
            ".kk.....kk..",
        ],
        &[
            ('k', Color::rgb(30, 30, 45)),
            ('w', Color::rgb(235, 235, 245)),
            ('b', Color::BLUE),
            ('g', Color::GREEN),
            ('r', Color::RED),
            ('y', Color::YELLOW),
        ],
    );
    let sheet = app.image_text(
        &[
            "GgGGgGGgRRRdRRRdUUUUUUUUcccccccc",
            "gGgGGgGGRRRdRRRdUUuuUUUUcddddddc",
            "nngnnngnddddddddUuUUuUUUcdcddcdc",
            "nnnnnnnnRdRRRdRRUUUUUUuucddccddc",
            "nnNnnnnnRdRRRdRRUUUUUuUUcddccddc",
            "nnnnnNnnddddddddUUuuUUUUcdcddcdc",
            "nNnnnnnnRRRdRRRdUuUUuUUUcddddddc",
            "nnnnnnNnRRRdRRRdUUUUUUUUcccccccc",
        ],
        &[
            ('G', Color::GREEN),
            ('g', Color::DARK_GREEN),
            ('n', Color::BROWN),
            ('N', Color::rgb(105, 70, 40)),
            ('R', Color::rgb(190, 80, 60)),
            ('d', Color::rgb(110, 60, 45)),
            ('U', Color::BLUE),
            ('u', Color::CYAN),
            ('c', Color::rgb(205, 160, 90)),
        ],
    );
    let mut pixels: Vec<Option<Color>> = Vec::new();
    for y in 0..16 {
        for x in 0..16 {
            let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
            let d = (dx * dx + dy * dy).sqrt();
            pixels.push(if d < 4.0 || d > 8.0 {
                None
            } else {
                Some(Color::rgb(250, (140 + 6 * y) as u8, (40 + 3 * x) as u8))
            });
        }
    }
    let ring = app.image(16, 16, &pixels);

    // a 12 x 12 floor on which the grass and earth tile comes six times each way
    let corners = [
        vec3(-6.0, 0.0, -6.0),
        vec3(-6.0, 0.0, 6.0),
        vec3(6.0, 0.0, 6.0),
        vec3(-6.0, 0.0, -6.0),
        vec3(6.0, 0.0, 6.0),
        vec3(6.0, 0.0, -6.0),
    ];
    let (a, b) = (0.0f32, 6.0f32);
    let places: [Vec2; 6] = [vec2(a, a), vec2(a, b), vec2(b * 0.25, b), vec2(a, a), vec2(b * 0.25, b), vec2(b * 0.25, a)];
    let ground = app.mesh_uv(&corners, &places);
    // a tent roof of two sloping halves with bricks
    let tent = [
        vec3(-1.5, 0.0, 1.0),
        vec3(0.0, 1.4, 1.0),
        vec3(0.0, 1.4, -1.0),
        vec3(-1.5, 0.0, 1.0),
        vec3(0.0, 1.4, -1.0),
        vec3(-1.5, 0.0, -1.0),
        vec3(1.5, 0.0, 1.0),
        vec3(0.0, 1.4, -1.0),
        vec3(0.0, 1.4, 1.0),
        vec3(1.5, 0.0, 1.0),
        vec3(1.5, 0.0, -1.0),
        vec3(0.0, 1.4, -1.0),
    ];
    // the bricks are the second quarter of the sheet
    let (l, r) = (0.25f32, 0.5f32);
    let t = [
        vec2(l, 1.0),
        vec2(l, 0.0),
        vec2(r, 0.0),
        vec2(l, 1.0),
        vec2(r, 0.0),
        vec2(r, 1.0),
        vec2(l, 1.0),
        vec2(r, 0.0),
        vec2(l, 0.0),
        vec2(l, 1.0),
        vec2(r, 1.0),
        vec2(r, 0.0),
    ];
    let roof = app.mesh_uv(&tent, &t);
    Scene { bot: bot, sheet: sheet, ring: ring, ground: ground, roof: roof, page: 1 }
}

// The turning things turn with the frame count, so that a longer script meets many angles.
pub fn frame(app: &mut App, s: &mut Scene) {
    if app.pressed(Key::Space) {
        s.page = 3 - s.page;
    }
    app.state_i("page", s.page);
    if s.page == 1 {
        flat(app, s);
    } else {
        solid(app, s);
    }
}

fn flat(app: &mut App, s: &Scene) {
    app.clear(Color::rgb(70, 90, 130));
    let tick = app.frame() as f32;
    // a strip of ground from the sheet's tiles, the last one cut off by the edge of the screen
    for i in 0..21 {
        app.part(0, 0, 8, 8).name_i("grass", i).sprite(s.sheet, i * 16 - 3, 164, 2);
    }
    for i in 0..4 {
        app.part(i * 8, 0, 8, 8).name_i("tile", i).sprite(s.sheet, 8 + i * 36, 8, 4);
    }
    // flips and quarter turns
    app.name("bot").sprite(s.bot, 10, 56, 3);
    app.flip(true, false).name("mirrored").sprite(s.bot, 54, 56, 3);
    app.flip(false, true).name("upended").sprite(s.bot, 98, 56, 3);
    app.flip(true, true).name("both").sprite(s.bot, 142, 56, 3);
    app.rotate(PI / 2.0).name("left").sprite(s.bot, 186, 56, 3);
    app.rotate(PI).name("over").sprite(s.bot, 230, 56, 3);
    app.rotate(-PI / 2.0).flip(true, false).name("right").sprite(s.bot, 274, 56, 3);
    // free turns, with tints
    for i in 0..7 {
        let tint = if i % 2 == 0 { Color::WHITE } else { Color::rgb(255, 150, 150) };
        app.tint(tint).rotate(0.37 * (i as f32) + 0.05 * tick).name_i("spin", i).sprite(s.bot, 12 + i * 44, 104, 2);
    }
    // order: a panel over the ring, a sprite over the panel, a line over both
    app.name("ring").sprite(s.ring, 250, 8, 3);
    app.name("panel").rect(276, 14, 30, 34, Color::DARK_BLUE);
    app.name("small").sprite(s.bot, 290, 24, 1);
    app.line(240, 44, 319, 8, Color::YELLOW);
    // cut by every edge
    app.name("west").sprite(s.ring, -20, 130, 3);
    app.name("east").rotate(0.6).sprite(s.ring, 300, 130, 3);
    app.name("north").sprite(s.bot, 200, -18, 3);
    app.part(2, 2, 5, 7).name("piece").sprite(s.bot, 180, 8, 4);
    app.name("title").text(8, 152, 1, Color::WHITE, "PICTURES");
}

fn solid(app: &mut App, s: &Scene) {
    app.clear(Color::SKY);
    let turn = 0.6 + 0.04 * (app.frame() as f32);
    app.camera_look(vec3(1.0, 4.2, 7.0), vec3(0.0, 0.6, 0.0));
    app.texture(s.sheet).name("ground").draw_mesh(s.ground, vec3(0.0, 0.0, 0.0), 1.0, Color::WHITE);
    app.texture(s.ring).turn(turn, 0.0, 0.0).name("box").cube(vec3(-2.6, 0.9, 0.5), vec3(1.8, 1.8, 1.8), Color::WHITE);
    app.texture(s.bot).turn(0.3, 0.0, 0.0).name("crate").cube(vec3(2.6, 0.9, 0.0), vec3(1.6, 1.8, 1.6), Color::rgb(200, 220, 255));
    app.texture(s.sheet).turn(-0.4, 0.0, 0.0).name("tent").draw_mesh(s.roof, vec3(0.0, 0.01, -1.5), 1.0, Color::WHITE);
    // a standing picture: a plane tipped up to face the camera
    app.texture(s.bot).turn(0.0, PI / 2.0, 0.0).name("sign").plane(vec3(0.2 * sin(turn), 1.3, 1.6 + 0.2 * cos(turn)), 1.6, 1.6, Color::WHITE);
    app.name("ball").sphere(vec3(-0.9, 0.5, 2.2), 0.5, Color::ORANGE);
    // a floor that reaches behind the camera
    app.texture(s.sheet).name("long").plane(vec3(7.5, 0.02, 4.0), 1.5, 12.0, Color::WHITE);
    app.name("title").text(8, 8, 2, Color::WHITE, "PICTURES IN 3D");
}

impl Scene {
    pub fn page(&self) -> i32 {
        self.page
    }
}
