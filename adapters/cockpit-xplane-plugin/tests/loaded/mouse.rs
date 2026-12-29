// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The mouse on the displays.

use cockpit_link::Phase;

use super::*;

const fn touch(phase: Phase, at: [f32; 2]) -> FromCockpit {
    FromCockpit::Touch {
        finger: 0,
        phase,
        at,
    }
}

/// X-Plane tells of the mouse on a display.
pub(crate) fn clicks(xplane: &XPlane, deck: &mut Deck) {
    assert_eq!(xplane.click(1), -1, "it takes clicks beside the screen");
    xplane.mouse(Bezel::Right, 100, 67);
    xplane.frame();
    assert_eq!(xplane.click(1), 1);
    xplane.mouse(Bezel::Right, 110, 67);
    assert_eq!(xplane.click(2), 1);
    xplane.mouse(Bezel::Right, -1, 0);
    xplane.frame();
    assert_eq!(xplane.click(3), 1, "the finger that went down is lifted");
    let expected = [
        touch(Phase::Down, [100.5, 700.5]),
        touch(Phase::Moved, [110.5, 700.5]),
        touch(Phase::Up, [110.5, 700.5]),
    ];
    assert_eq!(deck.said(3), expected.map(|said| (Place::RIGHT, said)));
    xplane.frame();
    assert_eq!(xplane.click(1), -1);
    // On the enlarged screen of the left one, whose picture has half the size.
    assert!(xplane.touch(Bezel::Left, [100, 67], 1));
    assert!(xplane.touch(Bezel::Left, [100, 67], 3));
    let at = [50.25, 350.25];
    let expected = [touch(Phase::Down, at), touch(Phase::Up, at)];
    assert_eq!(deck.said(2), expected.map(|said| (Place::LEFT, said)));
    // A display that goes dark under a finger has not been pressed.
    xplane.mouse(Bezel::Right, 100, 67);
    xplane.frame();
    assert_eq!(xplane.click(1), 1);
    until("the dark on the right", || {
        deck.show(Some(90), None);
        !xplane.frame()[1]
    });
    // The plugin tells the deck before it draws: a display that has gone dark in between is told of
    // with the next frame.
    xplane.frame();
    let at = [100.5, 700.5];
    let expected = [touch(Phase::Down, at), touch(Phase::Cancelled, at)];
    assert_eq!(deck.said(2), expected.map(|said| (Place::RIGHT, said)));
    assert_eq!(xplane.click(3), -1, "there is no finger to lift");
    xplane.mouse(Bezel::Right, -1, 0);
    both(xplane, deck);
}

/// The mouse on a screen in the 3D cockpit of which X-Plane does not tell.
pub(crate) fn in_the_cockpit(xplane: &XPlane, deck: &mut Deck) {
    // The window is 1280 by 800 and shows 1.6 m by 1 m there: the left screen is 320 by 240 around
    // its middle, the right one as large and 400 beside it.
    xplane.pointer([640, 400]);
    xplane.frame();
    assert_eq!(xplane.click(1), -1, "nobody knows where the screen is");
    xplane.own_aircraft();
    xplane.aircraft(true, 1.0);
    for beside in [[478, 400], [840, 400], [640, 278], [640, 522], [1_202, 400]] {
        xplane.pointer(beside);
        xplane.frame();
        assert_eq!((xplane.click(1), xplane.wheel(1)), (-1, -1), "{beside:?}");
    }
    // A quarter across and three quarters up.
    for (x, place, middle) in [
        (560, Place::LEFT, [128.0, 96.0]),
        (960, Place::RIGHT, [256.0, 192.0]),
    ] {
        xplane.pointer([x, 460]);
        xplane.frame();
        assert_eq!((xplane.click(1), xplane.click(3)), (1, 1));
        assert_eq!(xplane.wheel(-2), 1);
        let near = |at: [f32; 2]| {
            let [across, down] = [at[0] - middle[0], at[1] - middle[1]];
            across.abs() <= 2.0 && down.abs() <= 2.0
        };
        let said = deck.said(3);
        assert!(said.iter().all(|(at, _)| *at == place), "{said:?}");
        let said = said.into_iter().map(|(_, said)| said).collect::<Vec<_>>();
        assert!(
            matches!(said.as_slice(), [
                FromCockpit::Touch { phase: Phase::Down, at: down, .. },
                FromCockpit::Touch { phase: Phase::Up, at: up, .. },
                FromCockpit::Wheel { at: wheel, rows: -2.0 },
            ] if near(*down) && near(*up) && near(*wheel)),
            "{said:?}"
        );
    }
    let log = xplane.log();
    let told = log.matches("the left display: the wheel is turned in the 3D cockpit, -2");
    assert_eq!(told.count(), 1, "{log}");
    xplane.pointer([0, 0]);
    xplane.frame();
    both(xplane, deck);
}
