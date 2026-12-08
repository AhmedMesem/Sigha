


























use super::input::{Event, MouseButton};




pub const PX_PER_STEP: f32 = 40.0;


#[derive(Clone, Copy, Debug)]
struct Contact {
    id: i32,
    x: f32,
    y: f32,
}

#[derive(Default)]
pub struct Touch {
    
    
    contacts: Vec<Contact>,
    
    pointing: bool,
    
    
    
    last_centroid: Option<(f32, f32)>,
    
    
    pending: f32,
}

impl Touch {
    pub fn new() -> Touch {
        Touch::default()
    }

    
    
    pub fn contacts(&self) -> usize {
        self.contacts.len()
    }

    fn index(&self, id: i32) -> Option<usize> {
        self.contacts.iter().position(|c| c.id == id)
    }

    fn centroid(&self) -> Option<(f32, f32)> {
        if self.contacts.is_empty() {
            return None;
        }
        let n = self.contacts.len() as f32;
        let (mut x, mut y) = (0.0, 0.0);
        for c in &self.contacts {
            x += c.x;
            y += c.y;
        }
        Some((x / n, y / n))
    }

    
    pub fn down(&mut self, id: i32, x: f32, y: f32) -> Vec<Event> {
        let mut out = Vec::new();
        if self.index(id).is_some() {
            return out;
        }
        self.contacts.push(Contact { id, x, y });
        match self.contacts.len() {
            1 => {
                self.pointing = true;
                out.push(Event::PointerMove { x, y });
                out.push(Event::PointerDown { x, y, button: MouseButton::Left });
            }
            2 => {
                
                
                if self.pointing {
                    let at = self.contacts[0];
                    out.push(Event::PointerUp { x: at.x, y: at.y, button: MouseButton::Left });
                    self.pointing = false;
                }
                self.last_centroid = self.centroid();
                self.pending = 0.0;
            }
            _ => {}
        }
        out
    }

    
    pub fn motion(&mut self, id: i32, x: f32, y: f32) -> Vec<Event> {
        let mut out = Vec::new();
        let Some(i) = self.index(id) else {
            return out;
        };
        self.contacts[i].x = x;
        self.contacts[i].y = y;
        match self.contacts.len() {
            1 => {
                if self.pointing {
                    out.push(Event::PointerMove { x, y });
                }
            }
            _ => {
                let Some((cx, cy)) = self.centroid() else {
                    return out;
                };
                let (_, ly) = self.last_centroid.unwrap_or((cx, cy));
                self.last_centroid = Some((cx, cy));
                
                self.pending += (cy - ly) / PX_PER_STEP;
                let steps = self.pending.trunc();
                if steps != 0.0 {
                    self.pending -= steps;
                    out.push(Event::Scroll { dx: 0.0, dy: steps });
                }
            }
        }
        out
    }

    
    
    pub fn up(&mut self, id: i32) -> Vec<Event> {
        let mut out = Vec::new();
        let Some(i) = self.index(id) else {
            return out;
        };
        let was = self.contacts.len();
        let at = self.contacts.remove(i);
        if was == 1 {
            if self.pointing {
                out.push(Event::PointerUp { x: at.x, y: at.y, button: MouseButton::Left });
                self.pointing = false;
            }
            self.last_centroid = None;
            self.pending = 0.0;
        } else {
            
            
            
            self.last_centroid = self.centroid();
            if self.contacts.len() == 1 {
                let c = self.contacts[0];
                self.pointing = true;
                out.push(Event::PointerMove { x: c.x, y: c.y });
            }
        }
        out
    }

    
    
    
    pub fn cancel(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        if let Some(c) = self.contacts.first().copied() {
            if self.pointing {
                out.push(Event::PointerUp { x: c.x, y: c.y, button: MouseButton::Left });
            }
        }
        self.contacts.clear();
        self.pointing = false;
        self.last_centroid = None;
        self.pending = 0.0;
        out
    }
}

