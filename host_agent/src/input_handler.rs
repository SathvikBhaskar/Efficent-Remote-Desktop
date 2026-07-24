use enigo::{Enigo, Mouse, Keyboard, Key, Button, Coordinate, Settings, Direction, Axis};

pub struct InputHandler {
    enigo: Enigo,
    virtual_screen_x_offset: i32,
    virtual_screen_y_offset: i32,
    virtual_screen_width: i32,
    virtual_screen_height: i32,
}

impl InputHandler {
    pub fn new() -> Self {
        let enigo = Enigo::new(&Settings::default()).unwrap();
        let (w, h) = enigo.main_display().unwrap();
        
        Self {
            enigo,
            virtual_screen_x_offset: 0, 
            virtual_screen_y_offset: 0,
            virtual_screen_width: w as i32,
            virtual_screen_height: h as i32,
        }
    }

    pub fn move_mouse_normalized(&mut self, normalized_x: f64, normalized_y: f64) {
        let target_x = self.virtual_screen_x_offset + (normalized_x * self.virtual_screen_width as f64) as i32;
        let target_y = self.virtual_screen_y_offset + (normalized_y * self.virtual_screen_height as f64) as i32;

        match self.enigo.move_mouse(target_x, target_y, Coordinate::Abs) {
            Ok(_) => println!("Moved mouse to {}, {}", target_x, target_y),
            Err(e) => println!("ERROR moving mouse: {:?}", e),
        }
    }

    pub fn click(&mut self) {
        match self.enigo.button(Button::Left, Direction::Click) {
            Ok(_) => println!("Clicked mouse"),
            Err(e) => println!("ERROR clicking mouse: {:?}", e),
        }
    }

    pub fn right_click(&mut self) {
        let _ = self.enigo.button(Button::Right, Direction::Click);
    }

    pub fn type_text(&mut self, text: &str) {
        let _ = self.enigo.text(text);
    }

    pub fn press_key(&mut self, key: &str) {
        let k = match key {
            "Backspace" => Key::Backspace,
            "Enter" => Key::Return,
            _ => return,
        };
        let _ = self.enigo.key(k, Direction::Click);
    }

    pub fn press_ctrl_key(&mut self, char_key: char) {
        let _ = self.enigo.key(Key::Control, Direction::Press);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let k = match char_key {
            'a' => Key::A,
            'c' => Key::C,
            'v' => Key::V,
            _ => Key::Space,
        };
        let _ = self.enigo.key(k, Direction::Click);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let _ = self.enigo.key(Key::Control, Direction::Release);
    }

    pub fn press_shift_enter(&mut self) {
        let _ = self.enigo.key(Key::Shift, Direction::Press);
        let _ = self.enigo.key(Key::Return, Direction::Click);
        let _ = self.enigo.key(Key::Shift, Direction::Release);
    }

    pub fn press_win_key(&mut self) {
        let _ = self.enigo.key(Key::Windows, Direction::Click);
    }

    pub fn press_alt_tab(&mut self) {
        let _ = self.enigo.key(Key::Alt, Direction::Press);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let _ = self.enigo.key(Key::Tab, Direction::Click);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let _ = self.enigo.key(Key::Alt, Direction::Release);
    }

    pub fn press_volume_up(&mut self) {
        let _ = self.enigo.key(Key::VolumeUp, Direction::Click);
    }

    pub fn press_volume_down(&mut self) {
        let _ = self.enigo.key(Key::VolumeDown, Direction::Click);
    }

    pub fn press_volume_mute(&mut self) {
        let _ = self.enigo.key(Key::VolumeMute, Direction::Click);
    }


    pub fn mousedown(&mut self, button: &str) {
        let btn = if button == "right" { Button::Right } else { Button::Left };
        match self.enigo.button(btn, Direction::Press) {
            Ok(_) => println!("Mouse down {:?}", btn),
            Err(e) => println!("ERROR mouse down: {:?}", e),
        }
    }

    pub fn mouseup(&mut self, button: &str) {
        let btn = if button == "right" { Button::Right } else { Button::Left };
        match self.enigo.button(btn, Direction::Release) {
            Ok(_) => println!("Mouse up {:?}", btn),
            Err(e) => println!("ERROR mouse up: {:?}", e),
        }
    }

    pub fn scroll(&mut self, amount: i32) {
        let _ = self.enigo.scroll(amount, Axis::Vertical);
    }

    pub fn launch_app(&mut self, app_name: &str) {
        println!("Launching app: {}", app_name);
        // Map common app names to their Windows executable names/paths
        let cmd = match app_name.to_lowercase().as_str() {
            "chrome" => "chrome",
            "brave" => "brave",
            "vscode" => "code",
            "code" => "code",
            "explorer" => "explorer",
            "terminal" => "wt",
            "powershell" => "powershell",
            "spotify" => "spotify",
            "whatsapp" => "whatsapp:",
            "telegram" => "tg:",
            _ => app_name, // Fallback: just try running it directly
        };

        match std::process::Command::new("cmd")
            .args(["/C", "start", "", cmd])
            .spawn()
        {
            Ok(_) => println!("Launched {}", cmd),
            Err(e) => println!("Failed to launch {}: {:?}", cmd, e),
        }
    }

    pub fn toggle_boss_key(&mut self) {
        println!("Toggling Boss Key...");
        crate::boss_key::toggle_boss_key();
    }
}
