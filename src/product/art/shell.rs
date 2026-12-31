//! Static 500 × 500 illustrations in the same coordinates as the optional photos.
//! The green excess is the LED mask consumed by `LedPhoto` in the preview.

/// Signed distance inside a rounded rectangle, given its half extents.
fn inset(x: f32, y: f32, w: f32, h: f32, radius: f32) -> f32 {
    let dx = x.abs() - w + radius;
    let dy = y.abs() - h + radius;
    radius - dx.max(dy).min(0.) - (dx.max(0.).powi(2) + dy.max(0.).powi(2)).sqrt()
}

fn shine(distance: f32, width: f32) -> f32 {
    (1. - (distance / width).powi(2)).max(0.).powi(2)
}

fn grain(x: f32, y: f32) -> f32 {
    let n = (y as u32 * 500 + x as u32).wrapping_mul(0x9e37_79b9);
    let mixed = (n ^ (n >> 15)).wrapping_mul(0x85eb_ca6b);
    (mixed >> 24) as f32 / 32. - 4.
}

fn graphite(value: f32, edge: f32, led: f32) -> [u8; 4] {
    let blue = value * 1.13;
    let green = if led > 0. { blue + led } else { value * 1.04 };
    [
        (value * 0.92) as u8,
        green as u8,
        blue as u8,
        ((edge + 0.5).clamp(0., 1.) * 255.) as u8,
    ]
}

/// Recessed switch with a bevel catching the light from the upper left.
fn switch(x: f32, y: f32, w: f32, h: f32) -> f32 {
    let d = inset(x, y, w, h, 5.);
    if d < 0. {
        return 6.;
    }
    let light = 1. - 0.38 * x / w - 0.62 * y / h;
    21. + 24. * light + (light * 62. - 17.) * shine(d - 1., 1.8)
}

fn wheel(x: f32, y: f32) -> f32 {
    let d = inset(x, y, 16., 42., 13.);
    if d < 0. {
        return 6.;
    }
    let light = 0.28 + 0.72 * shine(y + 8., 50.);
    if x.abs() > 10. {
        return light * (46. + 145. * shine(x.abs() - 13., 2.8));
    }
    let tread = (y * 0.72 + x.abs() * 0.25).cos();
    12. + light * (35. + 24. * tread + 36. * tread.max(0.).powi(4)) * shine(x + 2., 19.)
}

pub(super) fn mouse(x: f32, y: f32) -> [u8; 4] {
    if !(100.0..380.).contains(&x) {
        return [0; 4];
    }
    let grain = grain(x, y);
    let x = x - 240.;
    // Narrow waist, flared buttons and an asymmetric palm rest.
    let palm = shine(y - 363., 204.);
    let width = 130. - (if x < 0. { 3. } else { 15. }) * shine(y - 204., 146.);
    let top = 10. + 14. * shine(x, 109.);
    let edge = inset(
        x - 7. * palm,
        y - 245. - top * 0.5,
        width,
        245. - top * 0.5,
        if y < 200. { 45. } else { width - 2. },
    );
    if edge < -0.5 {
        return [0; 4];
    }

    let rim = shine(edge - 1.2, 1.9);
    let mut surface = 18.
        + 19. * shine(x + 10., 160.)
        + 26. * shine(x + 63., 85.)
        + 19. * shine(y - 68., 154.)
        + 17. * shine(x - 90., 42.);
    surface *= 1. - 0.52 * shine(edge, 44.);
    surface += 19. * shine(edge - 9., 7.) + (86. - 0.39 * x) * rim;
    // Rubber grip below the side switches, set off by a polished seam.
    let grip = (if x < 0. { 38. } else { 20. }) * shine(y - 245., 211.);
    if edge < grip {
        let tread = ((x + y) * 0.75).cos() * ((x - y) * 0.75).cos();
        surface = 19. + 13. * tread + 49. * rim;
    } else if grip > 0. {
        surface += 31. * shine(edge - grip - 3., 2.) - 38. * shine(edge - grip, 2.);
    }

    let slot = inset(x, y - 128., 23., 88., 21.);
    if slot > 0. || (x.abs() < 2.5 && y < 60.) {
        if y < 153. {
            surface = wheel(x, y - 98.);
        } else {
            let dy = if y < 186. { y - 174. } else { y - 199. };
            surface = switch(x, dy, 16., 9.);
            if x.abs() < 5. && (dy.abs() < 1. || (y < 186. && x.abs() < 1. && dy.abs() < 5.)) {
                surface = 144.;
            }
        }
    } else {
        surface += 31. * shine(slot + 1.5, 2.) - 22. * shine(slot, 9.);
    }
    for (cx, cy) in [(-111., 177.), (-108., 248.)] {
        if inset(x - cx, y - cy, 14., 34., 8.) > 0. {
            surface = switch(x - cx, y - cy, 11., 31.);
        }
    }
    let dy = y - 355.;
    let stripe = (x + dy * 0.46).abs();
    let mark = -inset(stripe.min((stripe - 22.).abs()), dy, 4., 18., 1.);
    let led = 213. * (0.5 - mark).clamp(0., 1.) + 32. * shine(mark, 12.);
    graphite(surface + grain, edge, led)
}

pub(super) fn dock(x: f32, y: f32) -> [u8; 4] {
    if !(230.0..475.).contains(&x) || !(240.0..441.).contains(&y) {
        return [0; 4];
    }
    let grain = grain(x, y);
    let x = x - 353.;
    let base_x = x / (1. + 0.0015 * (y - 394.).min(0.));
    let base = inset(base_x, y - 379., 117., 58., 22.);
    let stem = inset(x, y - 332., 64., 49., 12.);
    let cap = inset(x, y - 288., 89., 44., 16.);
    let edge = base.max(stem).max(cap);
    if edge < -0.5 {
        return [0; 4];
    }
    let highlight = shine(x + 62., 49.);
    let mut surface = 16. + 31. * highlight;
    let mut led = 0.;
    if base > 0. {
        let deck = inset(base_x, y - 361., 117., 40., 22.);
        if deck > 0. {
            surface = 41. + 24. * highlight - 31. * shine(stem, 19.) + 72. * shine(deck - 1., 2.);
        } else if y > 409. {
            let band = inset(x, y - 372., 117., 54., 22.);
            led = 204. * (-band).clamp(0., 1.) + 39. * shine(band, 9.);
        }
    }
    if stem > 0. {
        surface = 22. + 22. * shine(x + 33., 56.) + 24. * shine(stem - 3., 2.)
            - 17. * shine(y - 326., 33.);
    }
    if cap > 0. {
        let plate = inset(x, y - 280., 89., 36., 16.);
        surface = 12. + 21. * highlight + 33. * shine(cap - 1., 1.5);
        if plate > 0. {
            surface = 44. + 17. * highlight - 0.29 * (y - 280.) + 74. * shine(plate - 1., 2.);
            let well = inset(x, y - 282., 40., 16., 14.);
            if well > 0. {
                surface = 21. + 11. * shine(well - 2., 2.);
            }
            let pad = inset(x.abs() - 61., y - 281., 11., 24., 6.);
            if pad > 0. {
                surface = 18. + 5. * y.cos() + 29. * shine(pad - 1., 1.5);
            }
            let dx = x.abs() - 20.;
            let dy = y - 282.;
            let radius = (dx * dx + dy * dy).sqrt();
            if radius < 7. {
                let gold = 0.66 + 0.34 * shine(radius - 5., 2.) + 0.51 * shine(dx + dy + 3., 5.);
                return [
                    (255. * gold) as u8,
                    (195. * gold) as u8,
                    (91. * gold) as u8,
                    255,
                ];
            }
            if radius < 13. {
                surface = 8. + 67. * shine(radius - 12., 1.5);
            }
        }
    }
    graphite(
        surface + grain * 0.65 + 56. * shine(edge - 0.8, 1.),
        edge,
        led,
    )
}

#[test]
fn wheel_and_side_switches_remain_under_the_assignment_pins() {
    for (x, y) in [
        (129., 177.),
        (132., 248.),
        (240., 74.),
        (240., 98.),
        (240., 122.),
    ] {
        assert_eq!(mouse(x, y)[3], 255);
    }
}

#[test]
fn led_masks_exclude_the_shell_and_charging_contacts() {
    let lit = |[r, g, b, a]: [u8; 4]| a > 0 && g.saturating_sub(r.max(b)) > 10;
    for x in [218., 240., 262.] {
        assert!(lit(mouse(x, 355.)));
    }
    assert!(lit(dock(353., 432.)));
    for y in 0..500 {
        for x in 0..500 {
            if lit(mouse(x as f32, y as f32)) {
                assert!((188..292).contains(&x) && (325..385).contains(&y));
            }
            if lit(dock(x as f32, y as f32)) {
                assert!(y > 409);
            }
        }
    }
}
