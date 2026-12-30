// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Fang Luo
//! A kept plan as decks have it in the files of their crews.

/// It was written once. If it can no longer be read, those files cannot either: it is not to be
/// written anew.
pub(super) const WRITTEN: &str = r#"{
 "name": "TO THE COAST",
 "origin": {
  "airport": {
   "ident": "AAAA",
   "region": "",
   "kind": "Airport",
   "at": {
    "lat_deg": 0.0,
    "lon_deg": 0.0
   },
   "is_locked": false
  },
  "runway": null,
  "altitude": {
   "low": null,
   "high": null,
   "is_level": false
  }
 },
 "destination": {
  "airport": {
   "ident": "BBBB",
   "region": "",
   "kind": "Airport",
   "at": {
    "lat_deg": 4.0,
    "lon_deg": 0.0
   },
   "is_locked": false
  },
  "runway": {
   "ident": "36",
   "threshold": {
    "lat_deg": 3.9,
    "lon_deg": 0.0
   },
   "course_deg": 0.0,
   "elevation_ft": 80.0
  },
  "altitude": {
   "low": 1000.0,
   "high": 1000.0,
   "is_level": false
  }
 },
 "legs": [
  {
   "point": {
    "ident": "HOME",
    "region": "",
    "kind": "Fix",
    "at": {
     "lat_deg": 0.1,
     "lon_deg": 0.0
    },
    "is_locked": false
   },
   "place": "BeforeDeparture",
   "source": "Own",
   "altitude": {
    "low": null,
    "high": null,
    "is_level": false
   }
  },
  {
   "point": {
    "ident": "ONE",
    "region": "",
    "kind": "Fix",
    "at": {
     "lat_deg": 1.0,
     "lon_deg": 0.0
    },
    "is_locked": true
   },
   "place": "Enroute",
   "source": "Own",
   "altitude": {
    "low": 18000.0,
    "high": 18000.0,
    "is_level": true
   }
  },
  {
   "point": {
    "ident": "A",
    "region": "",
    "kind": "Fix",
    "at": {
     "lat_deg": 1.1,
     "lon_deg": 0.0
    },
    "is_locked": false
   },
   "place": "Enroute",
   "source": {
    "Airway": {
     "route": "V1",
     "goes_on": false
    }
   },
   "altitude": {
    "low": 4500.0,
    "high": 4500.0,
    "is_level": false
   }
  },
  {
   "point": {
    "ident": "B",
    "region": "",
    "kind": "Fix",
    "at": {
     "lat_deg": 1.2,
     "lon_deg": 0.0
    },
    "is_locked": false
   },
   "place": "Enroute",
   "source": {
    "Airway": {
     "route": "V1",
     "goes_on": true
    }
   },
   "altitude": {
    "low": -100.0,
    "high": null,
    "is_level": false
   }
  },
  {
   "point": {
    "ident": "B",
    "region": "",
    "kind": "Fix",
    "at": {
     "lat_deg": 1.25,
     "lon_deg": 0.0
    },
    "is_locked": false
   },
   "place": "Enroute",
   "source": {
    "Along": {
     "nm": 2.0
    }
   },
   "altitude": {
    "low": null,
    "high": 9000.0,
    "is_level": false
   }
  },
  {
   "point": {
    "ident": "C",
    "region": "",
    "kind": "Fix",
    "at": {
     "lat_deg": 1.3,
     "lon_deg": 0.0
    },
    "is_locked": false
   },
   "place": "Enroute",
   "source": {
    "Airway": {
     "route": "V1",
     "goes_on": false
    }
   },
   "altitude": {
    "low": 5000.0,
    "high": 7000.0,
    "is_level": false
   }
  }
 ],
 "procedures": [
  {
   "airport": "AAAA",
   "key": "KEY",
   "title": "KEY",
   "kind": "Departure",
   "guidance": "Lpv",
   "transition": null,
   "runway": null,
   "is_changed": false
  },
  {
   "airport": "BBBB",
   "key": "OTHER",
   "title": "OTHER",
   "kind": "Arrival",
   "guidance": "Lpv",
   "transition": null,
   "runway": "36",
   "is_changed": true
  },
  {
   "airport": "BBBB",
   "key": "OTHER",
   "title": "OTHER",
   "kind": "Approach",
   "guidance": "Lpv",
   "transition": "HOME",
   "runway": "36",
   "is_changed": false
  }
 ]
}"#;
