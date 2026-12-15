use dynamicbar_native_preview::{
    dock::{Dock, near_edge},
    preferences::CompactSize,
    state::Bounds,
};

#[test]
fn side_choice_persists_without_changing_the_legacy_position_format() {
    use dynamicbar_native_preview::position::{Positions, save_layout};
    let root = std::env::temp_dir().join(format!(
        "nunvi-dock-save-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let old = Positions::default();
    let mut x = Positions::default();
    let mut y = Positions::default();
    let mut docks = Positions::default();
    x.set("monitor", 1000).unwrap();
    y.set("monitor", 380).unwrap();
    docks.set("monitor", Dock::Right.code()).unwrap();
    save_layout(&root, [&x, &y, &docks], [&old, &old, &old]).unwrap();
    assert_eq!(Positions::load(&root).unwrap(), x);
    assert_eq!(Positions::load(&root.join("vertical-position")).unwrap(), y);
    assert_eq!(Positions::load(&root.join("dock-position")).unwrap(), docks);
    assert_eq!(
        &std::fs::read(root.join("positions.db")).unwrap()[..8],
        b"DBPOS001"
    );
    std::fs::remove_file(root.join("dock-position/positions.db")).unwrap();
    std::fs::remove_dir(root.join("dock-position")).unwrap();
    std::fs::write(root.join("dock-position"), b"keep foreign file").unwrap();
    let mut changed = x.clone();
    changed.set("monitor", 0).unwrap();
    let mut changed_y = y.clone();
    changed_y.set("monitor", 900).unwrap();
    assert!(save_layout(&root, [&changed, &changed_y, &docks], [&x, &y, &docks]).is_err());
    assert_eq!(Positions::load(&root).unwrap(), x);
    assert_eq!(Positions::load(&root.join("vertical-position")).unwrap(), y);
    assert_eq!(
        std::fs::read(root.join("dock-position")).unwrap(),
        b"keep foreign file"
    );
    assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn saved_docks_reject_unknown_edges() {
    assert_eq!(Dock::default(), Dock::Top);
    for dock in [Dock::Top, Dock::Left, Dock::Right] {
        assert_eq!(Dock::from_code(dock.code()), Some(dock));
    }
    for code in [3, 1000, u16::MAX] {
        assert_eq!(Dock::from_code(code), None);
    }
}

#[test]
fn moving_an_attached_bar_vertically_does_not_undock_it() {
    let work = Bounds {
        x: -1920,
        y: -200,
        width: 1920,
        height: 1080,
    };
    assert_eq!(Dock::Left.dragged(work, (-1872, 180), 32, 128), Dock::Left);
    assert_eq!(Dock::Right.dragged(work, (-48, 184), 32, 128), Dock::Right);
    assert_eq!(Dock::Left.dragged(work, (-1700, 184), 32, 128), Dock::Top);
    assert_eq!(Dock::Right.dragged(work, (-220, 184), 32, 128), Dock::Top);
    assert_eq!(Dock::Left.dragged(work, (-1872, -195), 32, 128), Dock::Top);
}

#[test]
fn compact_sides_expand_inward_without_rotating_the_full_panel() {
    for (size, occupied, height) in [
        (CompactSize::Small, false, 104.0),
        (CompactSize::Medium, false, 112.0),
        (CompactSize::Large, true, 120.0),
    ] {
        for dock in [Dock::Left, Dock::Right] {
            assert_eq!(dock.size(occupied, size, 0.0), (64.0, height));
            assert_eq!(dock.size(occupied, size, 1.0), (584.0, 352.0));
            for p in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.5, 2.0] {
                let (w, h) = dock.size(occupied, size, p);
                assert!(w.is_finite() && h.is_finite());
                assert!((64.0..=584.0).contains(&w) && (104.0..=352.0).contains(&h));
            }
        }
    }
    assert_eq!(
        Dock::Top.size(true, CompactSize::Medium, 0.0),
        (280.0, 40.0)
    );
    assert_eq!(
        Dock::Top.size(true, CompactSize::Medium, 0.5),
        (432.0, 196.0)
    );
    assert_eq!(
        Dock::Top.size(true, CompactSize::Medium, 1.0),
        (584.0, 352.0)
    );
}

#[test]
fn every_opening_frame_stays_attached_to_its_edge_on_negative_monitors() {
    for work in [
        Bounds {
            x: -1920,
            y: -900,
            width: 1920,
            height: 900,
        },
        Bounds {
            x: -40,
            y: -20,
            width: 40,
            height: 20,
        },
    ] {
        for fraction in [0, 500, 1000, u16::MAX] {
            for width in [0, 64, 96, 280, 400, 584] {
                for dock in [Dock::Left, Dock::Right] {
                    let bounds = dock.place(work, width, 352, 500, fraction);
                    assert!(bounds.width >= 1 && bounds.width <= work.width);
                    assert!(bounds.height >= 1 && bounds.height <= work.height);
                    assert!(bounds.y >= work.y && bounds.y + bounds.height <= work.y + work.height);
                    match dock {
                        Dock::Left => assert_eq!(bounds.x, work.x),
                        Dock::Right => assert_eq!(bounds.x + bounds.width, work.x + work.width),
                        Dock::Top => unreachable!(),
                    }
                }
            }
        }
    }
    let work = Bounds {
        x: -1920,
        y: -900,
        width: 1920,
        height: 900,
    };
    assert_eq!(
        Dock::Top.place(work, 584, 352, 500, 1000),
        Bounds {
            x: -1252,
            y: -352,
            width: 584,
            height: 352
        }
    );
    assert_eq!(Dock::Left.place(work, 96, 280, 1000, 500).y, -590);
}

#[test]
fn side_content_keeps_a_whole_pixel_screen_anchor_at_each_dpi() {
    let current = Bounds {
        x: 0,
        y: 10,
        width: 96,
        height: 280,
    };
    let expanded = Bounds {
        x: 7,
        y: 20,
        width: 584,
        height: 352,
    };
    assert_eq!(
        Dock::Top.content_offset(current, expanded, 96, 0.0),
        (7.0, 8.0)
    );
    assert_eq!(
        Dock::Left.content_offset(current, expanded, 96, 0.0),
        (15.0, 10.0)
    );
    assert_eq!(
        Dock::Right.content_offset(current, expanded, 96, 0.0),
        (-1.0, 10.0)
    );
    let work = Bounds {
        x: -1919,
        y: -900,
        width: 1919,
        height: 1080,
    };
    for dpi in [96, 120, 144, 192] {
        let factor = dpi as f32 / 96.0;
        for dock in [Dock::Top, Dock::Left, Dock::Right] {
            let expanded = dock.place(
                work,
                (584.0 * factor) as i32,
                (352.0 * factor) as i32,
                500,
                500,
            );
            for progress in [0.0, 0.3, 0.7, 0.81, 1.0] {
                let current = dock.place(work, expanded.width - 7, expanded.height - 3, 500, 500);
                let (x, y) = dock.content_offset(current, expanded, dpi, progress);
                let (px, py) = (x * factor, y * factor);
                assert!((px - px.round()).abs() < 0.001 && (py - py.round()).abs() < 0.001);
                if progress >= 0.81 {
                    assert!((current.x as f32 + px - expanded.x as f32).abs() < 0.001);
                    if dock != Dock::Top {
                        assert!((current.y as f32 + py - expanded.y as f32).abs() < 0.001);
                    }
                }
            }
        }
    }
}

#[test]
fn side_silhouettes_mirror_inside_their_bounds_and_leave_room_for_navigation() {
    for (w, h) in [(64.0, 112.0), (96.0, 280.0), (584.0, 352.0)] {
        let left = Dock::Left.outline(w, h);
        let right = Dock::Right.outline(w, h);
        assert_eq!(left.len(), right.len());
        for (&(x, y), &(rx, ry)) in left.iter().zip(&right) {
            assert!((0.0..=w).contains(&x) && (0.0..=h).contains(&y));
            assert!((x + rx - w).abs() < 0.001 && (y - ry).abs() < 0.001);
        }
        if w == 584.0 {
            for outline in [&left, &right] {
                for x in [40.0, 100.0, 226.0, 424.0] {
                    assert!(contains(outline, (x, 14.0)), "navigation clipped at {x}");
                }
            }
        }
    }
}

fn contains(points: &[(f32, f32)], point: (f32, f32)) -> bool {
    let mut inside = false;
    for (a, b) in points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .take(points.len())
    {
        if (a.1 > point.1) != (b.1 > point.1)
            && point.0 < (b.0 - a.0) * (point.1 - a.1) / (b.1 - a.1) + a.0
        {
            inside = !inside;
        }
    }
    inside
}

#[test]
fn dragging_near_edges_prefers_the_top_corner_and_nearest_side() {
    let work = Bounds {
        x: -1920,
        y: -900,
        width: 1920,
        height: 900,
    };
    assert_eq!(near_edge(work, (-1910, -895), 24), Some(Dock::Top));
    assert_eq!(near_edge(work, (-1910, -400), 24), Some(Dock::Left));
    assert_eq!(near_edge(work, (50, -400), 24), Some(Dock::Right));
    assert_eq!(near_edge(work, (-960, -400), 24), None);
    assert_eq!(near_edge(work, (-1921, -400), -1), Some(Dock::Left));
}

#[test]
fn side_icon_rail_keeps_its_size_when_music_starts_or_stops() {
    for dock in [Dock::Left, Dock::Right] {
        for size in [CompactSize::Small, CompactSize::Medium, CompactSize::Large] {
            assert_eq!(dock.size(false, size, 0.0), dock.size(true, size, 0.0));
        }
    }
}

#[test]
fn hidden_rail_only_reveals_at_its_own_edge() {
    let b = Bounds {
        x: -100,
        y: 200,
        width: 64,
        height: 112,
    };
    assert!(Dock::Left.reveal_hit(b, (-100, 250), 4));
    assert!(!Dock::Left.reveal_hit(b, (-95, 250), 4));
    assert!(Dock::Right.reveal_hit(b, (-37, 250), 4));
    assert!(!Dock::Right.reveal_hit(b, (-50, 250), 4));
    assert!(Dock::Top.reveal_hit(b, (-70, 200), 4));
    assert!(!Dock::Top.reveal_hit(b, (-70, 210), 4));
    assert!(!Dock::Left.reveal_hit(b, (-100, 312), 4));
}

#[test]
fn hidden_hint_is_small_centered_and_inside_its_activation_edge() {
    let bounds = Bounds {
        x: -800,
        y: 120,
        width: 64,
        height: 112,
    };
    for dpi in [96, 144, 192] {
        for dock in [Dock::Top, Dock::Left, Dock::Right] {
            let hint = dock.hint_bounds(bounds, dpi);
            assert!(hint.width > 0 && hint.height > 0);
            assert!(hint.x >= bounds.x && hint.y >= bounds.y);
            assert!(hint.x + hint.width <= bounds.x + bounds.width);
            assert!(hint.y + hint.height <= bounds.y + bounds.height);
            assert!(dock.reveal_hit(
                bounds,
                (hint.x + hint.width / 2, hint.y + hint.height / 2),
                hint.width.min(hint.height)
            ));
            if dock == Dock::Top {
                assert_eq!(hint.y, bounds.y);
            } else {
                assert_eq!(hint.y + hint.height / 2, bounds.y + bounds.height / 2);
            }
        }
    }
}

#[test]
fn larger_sizes_give_panels_more_room_without_scaling_content() {
    let mut previous = (0.0, 0.0);
    for step in 0..=8 {
        let size = CompactSize::from_step(step);
        let closed = Dock::Top.size(true, size, 0.0);
        let open = Dock::Top.size(true, size, 1.0);
        assert_eq!(closed.1, 40.0);
        assert!(closed.0 > previous.0);
        assert!(open.0 >= 584.0 && open.1 >= 352.0);
        assert!(open.0 >= previous.1);
        assert_eq!(Dock::Left.size(true, size, 1.0), open);
        previous = (closed.0, open.0);
    }
    assert_eq!(
        Dock::Top.size(true, CompactSize::from_step(8), 1.0),
        (760.0, 352.0)
    );
    assert_eq!(CompactSize::from_step(255).step(), 8);
}
