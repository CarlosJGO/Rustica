use std::{
    collections::{HashSet, VecDeque},
    hash::{BuildHasher, RandomState},
};

const TRAIL_LIMIT: usize = 500;

#[derive(Default)]
pub struct Order {
    list: Vec<i32>,
    queue: VecDeque<i32>,
    current: Option<i32>,
    anchor: Option<i32>,
    shuffle: bool,
    bag: Vec<i32>,
    trail: Vec<i32>,
    at: usize,
}

impl Order {
    pub fn set_list(&mut self, list: Vec<i32>) {
        let known: HashSet<i32> = list.iter().copied().collect();
        self.list = list;
        self.queue.retain(|id| known.contains(id));
        self.bag.retain(|id| known.contains(id));
        self.trail.retain(|id| known.contains(id));
        self.at = self
            .current
            .and_then(|current| self.trail.iter().rposition(|id| *id == current))
            .unwrap_or(self.trail.len().saturating_sub(1));
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        self.shuffle = shuffle;
        self.bag.clear();
        self.trail = self.current.into_iter().collect();
        self.at = 0;
        self.anchor = self.current.or(self.anchor);
    }

    pub fn queue(&self) -> impl Iterator<Item = i32> + '_ {
        self.queue.iter().copied()
    }

    pub fn enqueue(&mut self, id: i32) {
        self.queue.push_back(id);
    }

    pub fn select(&mut self, id: i32) {
        self.anchor = Some(id);
        self.visit(id);
    }

    pub fn peek(&mut self) -> Option<i32> {
        if let Some(id) = self.queue.front() {
            return Some(*id);
        }
        if !self.shuffle {
            let next = self.neighbour(1);
            return if next == self.current && self.current != self.anchor {
                self.neighbour(2)
            } else {
                next
            };
        }
        if let Some(id) = self.trail.get(self.at + 1) {
            return Some(*id);
        }
        if self.bag.is_empty() {
            self.fill_bag();
        }
        self.bag.last().copied()
    }

    pub fn advance(&mut self) -> Option<i32> {
        let id = self.peek()?;
        if self.queue.pop_front().is_some() {
            self.visit(id);
        } else if self.shuffle && self.at + 1 < self.trail.len() {
            self.at += 1;
            self.current = Some(id);
        } else {
            self.select(id);
        }
        Some(id)
    }

    pub fn back(&mut self) -> Option<i32> {
        if self.shuffle {
            if self.at > 0 {
                self.at -= 1;
                self.current = self.trail.get(self.at).copied();
            }
            return self.current;
        }
        let id = if self.current != self.anchor {
            self.anchor
        } else {
            self.neighbour(-1)
        }?;
        self.select(id);
        Some(id)
    }

    fn visit(&mut self, id: i32) {
        self.current = Some(id);
        self.bag.retain(|other| *other != id);
        if !self.shuffle {
            return;
        }
        self.trail.truncate(self.at + 1);
        self.trail.push(id);
        if self.trail.len() > TRAIL_LIMIT {
            self.trail.remove(0);
        }
        self.at = self.trail.len() - 1;
    }

    fn neighbour(&self, step: isize) -> Option<i32> {
        let count = self.list.len() as isize;
        if count == 0 {
            return None;
        }
        let place = self
            .anchor
            .and_then(|anchor| self.list.iter().position(|id| *id == anchor));
        let next = match place {
            Some(place) => (place as isize + step).rem_euclid(count),
            None => 0,
        };
        Some(self.list[next as usize])
    }

    fn fill_bag(&mut self) {
        self.bag = self.list.clone();
        let mut state = RandomState::new().hash_one(self.list.len()) | 1;
        for place in (1..self.bag.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            self.bag.swap(place, (state % (place as u64 + 1)) as usize);
        }
        if self.bag.len() > 1 {
            let current = self.current;
            self.bag.retain(|id| Some(*id) != current);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(count: i32) -> Order {
        let mut order = Order::default();
        order.set_list((1..=count).collect());
        order
    }

    #[test]
    fn sequential_wraps_both_ways() {
        let mut order = order(3);
        order.select(3);
        assert_eq!(order.advance(), Some(1));
        assert_eq!(order.back(), Some(3));
        assert_eq!(order.back(), Some(2));
    }

    #[test]
    fn queue_plays_in_order_and_then_returns_to_the_list() {
        let mut order = order(9);
        order.select(2);
        order.enqueue(7);
        order.enqueue(5);
        assert_eq!(order.peek(), Some(7));
        assert_eq!(order.advance(), Some(7));
        assert_eq!(order.advance(), Some(5));
        assert_eq!(order.advance(), Some(3));
    }

    #[test]
    fn queueing_the_following_song_does_not_play_it_twice() {
        let mut order = order(9);
        order.select(2);
        order.enqueue(3);
        assert_eq!(order.advance(), Some(3));
        assert_eq!(order.advance(), Some(4));
    }

    #[test]
    fn back_from_a_queued_song_returns_to_the_list() {
        let mut order = order(9);
        order.select(2);
        order.enqueue(7);
        order.advance();
        assert_eq!(order.back(), Some(2));
    }

    #[test]
    fn shuffle_visits_everything_once_per_round() {
        let mut order = order(50);
        order.select(10);
        order.set_shuffle(true);
        let mut seen = vec![10];
        for _ in 0..49 {
            let expected = order.peek();
            let id = order.advance();
            assert_eq!(id, expected);
            seen.push(id.unwrap());
        }
        seen.sort_unstable();
        assert_eq!(seen, (1..=50).collect::<Vec<_>>());
        let last = order.current;
        assert_ne!(order.advance(), last);
    }

    #[test]
    fn shuffle_goes_back_and_forward_over_the_same_songs() {
        let mut order = order(20);
        order.select(1);
        order.set_shuffle(true);
        let second = order.advance();
        let third = order.advance();
        assert_eq!(order.back(), second);
        assert_eq!(order.back(), Some(1));
        assert_eq!(order.back(), Some(1));
        assert_eq!(order.advance(), second);
        assert_eq!(order.advance(), third);
    }

    #[test]
    fn queue_works_while_shuffling() {
        let mut order = order(20);
        order.select(1);
        order.set_shuffle(true);
        order.enqueue(9);
        order.enqueue(4);
        assert_eq!(order.advance(), Some(9));
        assert_eq!(order.advance(), Some(4));
        assert_eq!(order.back(), Some(9));
    }

    #[test]
    fn small_lists_do_not_break() {
        let mut empty = order(0);
        assert_eq!(empty.advance(), None);
        assert_eq!(empty.back(), None);
        empty.set_shuffle(true);
        assert_eq!(empty.advance(), None);
        let mut single = order(1);
        single.set_shuffle(true);
        assert_eq!(single.advance(), Some(1));
        assert_eq!(single.advance(), Some(1));
    }

    #[test]
    fn removed_songs_leave_the_queue() {
        let mut order = order(5);
        order.select(1);
        order.enqueue(5);
        order.enqueue(3);
        order.set_list(vec![1, 2, 3]);
        assert_eq!(order.advance(), Some(3));
        assert_eq!(order.advance(), Some(2));
    }
}
