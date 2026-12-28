// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! The controls of a cockpit as they are built, whatever a deck does with them.

/// A ring of a knob that has two. A press of such a knob is one of its small ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ring {
    /// The outer one.
    Large,
    /// The inner one.
    Small,
}

/// A knob with two rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum TwoRings {
    /// The frequency of the navigation radios.
    Nav = 64,
    /// The frequency of the communication radios.
    Com = 66,
    /// The altimeter setting with the large ring, the course with the small one.
    SettingAndCourse = 68,
    /// The selected altitude.
    Altitude = 70,
    /// The cursor and the pages. On a display with a knob at each side, the right one.
    Pages = 72,
    /// The left knob of a display with one at each side.
    Left = 74,
    /// The volume of the audio panel.
    Audio = 76,
}

impl TwoRings {
    /// Every one.
    pub const ALL: [Self; 7] = [
        Self::Nav,
        Self::Com,
        Self::SettingAndCourse,
        Self::Altitude,
        Self::Pages,
        Self::Left,
        Self::Audio,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Nav => "nav",
            Self::Com => "com",
            Self::SettingAndCourse => "setting_and_course",
            Self::Altitude => "altitude",
            Self::Pages => "pages",
            Self::Left => "left",
            Self::Audio => "audio",
        }
    }
}

/// Declares the keys and knobs with their numbers and names, and [`Key::ALL`].
macro_rules! keys {
    ($($(#[doc = $doc:literal])+ $name:ident = $number:literal, $text:literal,)+) => {
        /// A key, a knob of one ring, or a stick.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr(u16)]
        pub enum Key {
            $($(#[doc = $doc])+ $name = $number,)+
        }

        impl Key {
            /// Every one.
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            pub(crate) const fn name(self) -> &'static str {
                match self {
                    $(Self::$name => $text,)+
                }
            }
        }
    };
}

keys! {
    /// The volume of the navigation radios, a knob that can be pressed.
    NavVolume = 32, "nav_volume",
    /// The volume of the communication radios, a knob that can be pressed.
    ComVolume = 33, "com_volume",
    /// Swaps the frequencies of the navigation radio.
    NavTransfer = 34, "nav_transfer",
    /// Swaps the frequencies of the communication radio.
    ComTransfer = 35, "com_transfer",
    /// The selected heading, a knob that can be pressed.
    Heading = 36, "heading",
    /// The range and the pointer: a stick that is turned, pressed and tilted.
    Stick = 37, "stick",
    /// Direct to a waypoint.
    DirectTo = 38, "direct_to",
    /// The flight plan.
    FlightPlan = 39, "flight_plan",
    /// The menu of the page.
    Menu = 40, "menu",
    /// The procedures.
    Procedures = 41, "procedures",
    /// Takes what was entered.
    Enter = 42, "enter",
    /// Takes it back.
    Clear = 43, "clear",
    /// Back to the page before.
    Back = 44, "back",
    /// The middle knob of a touch controller, which has one ring and can be pressed.
    Middle = 45, "middle",
    /// The nearest airports and stations.
    Nearest = 46, "nearest",
    /// The selected altitude, a knob of one ring that can be pressed.
    SelectedAltitude = 47, "selected_altitude",
    /// The autopilot.
    Autopilot = 96, "autopilot",
    /// The flight director.
    Director = 97, "director",
    /// The heading mode.
    HeadingMode = 98, "heading_mode",
    /// The navigation mode.
    NavMode = 99, "nav_mode",
    /// The approach mode.
    ApproachMode = 100, "approach_mode",
    /// The altitude mode.
    AltitudeMode = 101, "altitude_mode",
    /// The vertical speed mode.
    VerticalSpeedMode = 102, "vertical_speed_mode",
    /// The vertical navigation mode.
    VerticalNavMode = 103, "vertical_nav_mode",
    /// The airspeed mode.
    AirspeedMode = 104, "airspeed_mode",
    /// The back course mode.
    BackCourseMode = 105, "back_course_mode",
    /// Raises the nose.
    NoseUp = 106, "nose_up",
    /// Lowers the nose.
    NoseDown = 107, "nose_down",
    /// The wheel that lowers the nose, turned clockwise, and raises it.
    NoseWheel = 108, "nose_wheel",
    /// The yaw damper.
    YawDamper = 109, "yaw_damper",
    /// The track mode.
    TrackMode = 110, "track_mode",
    /// Levels the wings and holds the altitude.
    Level = 111, "level",
    /// The microphone to the first communication radio.
    MicCom1 = 128, "mic_com1",
    /// The microphone to the second one.
    MicCom2 = 129, "mic_com2",
    /// The microphone to the third one.
    MicCom3 = 130, "mic_com3",
    /// Listens to the first communication radio.
    HearCom1 = 131, "hear_com1",
    /// Listens to the second one.
    HearCom2 = 132, "hear_com2",
    /// Listens to the third one.
    HearCom3 = 133, "hear_com3",
    /// Listens to the first navigation radio.
    HearNav1 = 134, "hear_nav1",
    /// Listens to the second one.
    HearNav2 = 135, "hear_nav2",
    /// Listens to the distance measuring equipment.
    HearDme = 136, "hear_dme",
    /// Listens to the direction finder.
    HearAdf = 137, "hear_adf",
    /// Listens to the auxiliary source.
    HearAuxiliary = 138, "hear_auxiliary",
    /// Listens to the marker beacons, or silences the one that is heard.
    Marker = 139, "marker",
    /// The marker receiver hears farther.
    MarkerSensitivity = 140, "marker_sensitivity",
    /// The speaker in the cabin.
    Speaker = 141, "speaker",
    /// Speaks to the passengers.
    Address = 142, "address",
    /// The intercom of the pilot.
    IntercomPilot = 143, "intercom_pilot",
    /// The intercom of the copilot.
    IntercomCopilot = 144, "intercom_copilot",
    /// The intercom of the passengers.
    IntercomPassengers = 145, "intercom_passengers",
    /// The telephone.
    Telephone = 146, "telephone",
    /// The first source of music.
    Music1 = 147, "music1",
    /// The second source of music.
    Music2 = 148, "music2",
    /// Plays the last radio call again.
    Play = 149, "play",
    /// The squelch of the intercom by hand.
    Squelch = 150, "squelch",
    /// Swaps the first two communication radios.
    ComSwap = 151, "com_swap",
    /// The red one: each display shows what is needed to fly.
    Backup = 152, "backup",
}

/// A control. Its number is never used for another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    /// A key below the picture, 1 to 31 from the left.
    Softkey(u8),
    /// A key, a knob of one ring, or a stick.
    Key(Key),
    /// A ring of a knob that has two.
    Knob(TwoRings, Ring),
    /// One that is not known here. A deck does nothing with it, and writes it in its log once.
    Other(u16),
}

/// The most softkeys that there are numbers for. There is no softkey 0.
const MOST_SOFTKEYS: u8 = 31;

impl Control {
    /// Its number.
    #[must_use]
    pub const fn number(self) -> u16 {
        match self {
            Self::Softkey(number) => number as u16,
            Self::Key(key) => key as u16,
            Self::Knob(knob, Ring::Large) => knob as u16,
            // The number of every knob is even.
            Self::Knob(knob, Ring::Small) => knob as u16 | 1,
            Self::Other(number) => number,
        }
    }

    /// The control of this number.
    #[must_use]
    pub fn of(number: u16) -> Self {
        let softkey = u8::try_from(number).ok();
        if let Some(softkey) = softkey.filter(|softkey| (1..=MOST_SOFTKEYS).contains(softkey)) {
            return Self::Softkey(softkey);
        }
        if let Some(key) = Key::ALL.iter().find(|key| **key as u16 == number) {
            return Self::Key(*key);
        }
        let ring = if number & 1 == 0 {
            Ring::Large
        } else {
            Ring::Small
        };
        let mut knobs = TwoRings::ALL.into_iter();
        knobs
            .find(|knob| *knob as u16 == number & !1)
            .map_or(Self::Other(number), |knob| Self::Knob(knob, ring))
    }
}

/// Where a stick is pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Direction {
    /// Up.
    Up = 0,
    /// Up and to the right.
    UpRight = 1,
    /// To the right.
    Right = 2,
    /// Down and to the right.
    DownRight = 3,
    /// Down.
    Down = 4,
    /// Down and to the left.
    DownLeft = 5,
    /// To the left.
    Left = 6,
    /// Up and to the left.
    UpLeft = 7,
}

impl Direction {
    /// Every one, clockwise from the top.
    pub const ALL: [Self; 8] = [
        Self::Up,
        Self::UpRight,
        Self::Right,
        Self::DownRight,
        Self::Down,
        Self::DownLeft,
        Self::Left,
        Self::UpLeft,
    ];

    pub(crate) const fn number(self) -> u8 {
        self as u8
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::UpRight => "up_right",
            Self::Right => "right",
            Self::DownRight => "down_right",
            Self::Down => "down",
            Self::DownLeft => "down_left",
            Self::Left => "left",
            Self::UpLeft => "up_left",
        }
    }

    pub(crate) fn of(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }
}
