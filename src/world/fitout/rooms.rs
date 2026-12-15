//! Room connections inside the reserved circulation envelope. Like the
//! furniture, all thresholds are measured from the front of the wing.
use super::*;

impl<F: FnMut(Fixture)> Wing<F> {
    pub(super) fn garden_house(&mut self, ensuite: bool) {
        let (w, d) = (self.w, self.d);
        if self.sign < 0. {
            // A through utility room: enter by the coats from the front
            // crossing, turn right into the house or continue to the study bed.
            let split = d - 4.9;
            self.partition(false, 0., (0., w), 1.49, 1.1);
            self.partition(true, 0., (0., split), 2.85, 1.1);
            self.wall(Rect(w, split * 0.5, 0.14, split));
            self.sink(2.73, 0.55);
            self.house(split);
            return;
        }

        // Sitting room at the porch. Keep a full-depth dining/kitchen strip
        // facing the garden; put the sleeping suite *alongside* it. A shared
        // bath opens off the dressing hall; a private one can only be reached
        // through the bedroom, with a separate eat-in kitchen in that plan.
        let hall = w - 4.15;
        let turn = 4.25;
        self.living(1.55, 1.1);
        self.dining(1.56, d - 3.12);
        self.kitchen(1.56, d - 0.58, 1.);
        self.wall(Rect(hall + 2.075, 0., 4.15, 0.14));
        self.wall(Rect(w, d * 0.5, 0.14, d));
        if ensuite {
            self.wall(Rect(0., (turn + d) * 0.5, 0.14, d - turn));
            self.partition(false, turn, (0., hall), hall - 1.25, 1.35);
            self.partition(true, hall, (0., d), turn + 1.25, 1.1);
        } else {
            self.partition(true, hall, (0., d), 3.18, 1.1);
        }
        self.partition(false, turn, (hall, w), w - 1.34, 1.1);
        self.washroom(0.);
        self.bed(w - 1.63, d - 1.29, 1.62);
        self.block(
            Rect(hall + 0.58, d - 1.24, 0.74, 1.93),
            2.1,
            self.style.wood,
        );
    }

    pub(super) fn sales_rooms(&mut self, food: bool, end: f32) {
        // The first display stays on the public side of the till. In a
        // shop, continue behind it into a showroom, then on to stock. In a
        // restaurant the dining room has its own entrance from the spine,
        // so a server can leave prep without crossing the queue. The first
        // three metres of each row are reserved by shop() for this run.
        let cut = if food { 3.59 } else { 3.26 };
        self.wall(Rect(self.w, (end + cut) * 0.5, 0.14, end - cut));
        if food {
            self.wall(Rect(self.w * 0.5, cut, self.w, 0.14));
            self.partition(true, 0., (cut, end), cut + 1.1, 1.64);
        } else {
            self.partition(false, cut, (0., self.w), 2.03, 1.8);
            self.wall(Rect(0., (end + cut) * 0.5, 0.14, end - cut));
        }
    }

    pub(super) fn dining_rooms(&mut self, separate: bool) {
        // Cross between pairs of tables, not through the chairs. One plan
        // has two independently bookable rooms; the other links the bays
        // into a loop back to the front through the central passage.
        let (w, d) = (self.w, self.d);
        let cut = 3.595;
        self.wall(Rect(w, d * 0.5, 0.14, d));
        self.partition(false, 0., (0., w), 2.79, 1.64);
        self.wall(Rect(0., cut * 0.5, 0.14, cut));
        if separate {
            self.wall(Rect(w * 0.5, cut, w, 0.14));
        } else {
            self.partition(false, cut, (0., w), 2.79, 1.64);
        }
        self.partition(true, 0., (cut, d), 7.445, 1.8);
    }
}
