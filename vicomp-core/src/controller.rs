//! Controller Management with gilrs/XInput Support

use gilrs::{Gilrs, Event, EventType, Button, Axis, GamepadId, PowerInfo};
use crate::{CoreError, CoreResult, config::{ControllerConfig, ButtonMapping}};
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use tracing::{info, warn, debug};

/// Controller state
#[derive(Debug, Clone)]
pub struct ControllerState {
    pub id: GamepadId,
    pub name: String,
    pub is_connected: bool,
    pub power_info: PowerInfo,
    pub buttons: HashMap<Button, f32>,
    pub axes: HashMap<Axis, f32>,
    pub vendor_id: u16,
    pub product_id: u16,
}

/// Controller type detection
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerType {
    Unknown,
    XboxOne,
    XboxSeries,
    Xbox360,
    DualSense,
    DualShock4,
    SwitchPro,
    Generic,
}

impl ControllerState {
    pub fn controller_type(&self) -> ControllerType {
        match (self.vendor_id, self.product_id) {
            (0x045E, 0x02D1) | (0x045E, 0x02DD) | (0x045E, 0x02E0) | (0x045E, 0x02E3) => ControllerType::XboxOne,
            (0x045E, 0x0B00) | (0x045E, 0x0B05) | (0x045E, 0x0B12) | (0x045E, 0x0B13) => ControllerType::XboxSeries,
            (0x045E, 0x028E) | (0x045E, 0x028F) | (0x045E, 0x0291) => ControllerType::Xbox360,
            (0x054C, 0x0CE6) => ControllerType::DualSense,
            (0x054C, 0x09CC) | (0x054C, 0x05C4) => ControllerType::DualShock4,
            (0x057E, 0x2009) => ControllerType::SwitchPro,
            _ => ControllerType::Generic,
        }
    }

    pub fn icon_name(&self) -> &'static str {
        match self.controller_type() {
            ControllerType::XboxOne | ControllerType::XboxSeries | ControllerType::Xbox360 => "xbox",
            ControllerType::DualSense => "dualsense",
            ControllerType::DualShock4 => "dualshock4",
            ControllerType::SwitchPro => "switch_pro",
            _ => "generic",
        }
    }
}

/// Controller Manager
pub struct ControllerManager {
    gilrs: Arc<Mutex<Gilrs>>,
    controllers: Arc<Mutex<HashMap<GamepadId, ControllerState>>>,
    config: ControllerConfig,
    event_buffer: Arc<Mutex<Vec<ControllerEvent>>>,
}

#[derive(Debug, Clone)]
pub struct ControllerEvent {
    pub id: GamepadId,
    pub event_type: ControllerEventType,
    pub timestamp: std::time::Instant,
}

#[derive(Debug, Clone)]
pub enum ControllerEventType {
    Connected { name: String, vendor_id: u16, product_id: u16 },
    Disconnected,
    ButtonPressed(Button),
    ButtonReleased(Button),
    ButtonChanged(Button, f32),
    AxisChanged(Axis, f32),
}

impl ControllerManager {
    pub fn new(config: ControllerConfig) -> CoreResult<Self> {
        let gilrs = Gilrs::new()
            .map_err(|e| CoreError::ControllerInit(e.to_string()))?;

        let mut manager = Self {
            gilrs: Arc::new(Mutex::new(gilrs)),
            controllers: Arc::new(Mutex::new(HashMap::new())),
            config,
            event_buffer: Arc::new(Mutex::new(Vec::new())),
        };

        // Initial scan
        manager.scan_controllers()?;
        
        Ok(manager)
    }

    /// Scan for connected controllers
    pub fn scan_controllers(&mut self) -> CoreResult<()> {
        let mut gilrs = self.gilrs.lock().unwrap();
        let mut controllers = self.controllers.lock().unwrap();
        let mut events = self.event_buffer.lock().unwrap();

        for (id, gamepad) in gilrs.gamepads() {
            if !controllers.contains_key(&id) {
                let name = gamepad.name().to_string();
                let power_info = gamepad.power_info();
                let (vendor_id, product_id) = Self::get_vendor_product_id(&gamepad);

                let state = ControllerState {
                    id,
                    name: name.clone(),
                    is_connected: true,
                    power_info,
                    buttons: HashMap::new(),
                    axes: HashMap::new(),
                    vendor_id,
                    product_id,
                };

                controllers.insert(id, state);
                events.push(ControllerEvent {
                    id,
                    event_type: ControllerEventType::Connected { name: name.clone(), vendor_id, product_id },
                    timestamp: std::time::Instant::now(),
                });

                info!("Controller connected: {} (VID: {:04X}, PID: {:04X})", name, vendor_id, product_id);
            }
        }

        // Check for disconnected
        let connected_ids: Vec<_> = gilrs.gamepads().map(|(id, _)| id).collect();
        controllers.retain(|id, state| {
            if !connected_ids.contains(id) && state.is_connected {
                events.push(ControllerEvent {
                    id: *id,
                    event_type: ControllerEventType::Disconnected,
                    timestamp: std::time::Instant::now(),
                });
                warn!("Controller disconnected: {}", state.name);
                false
            } else {
                true
            }
        });

        Ok(())
    }

    /// Update controller states (call each frame)
    pub fn update(&mut self) -> CoreResult<()> {
        let mut gilrs = self.gilrs.lock().unwrap();
        let mut controllers = self.controllers.lock().unwrap();
        let mut events = self.event_buffer.lock().unwrap();

        // Process gilrs events
        while let Some(event) = gilrs.next_event() {
            match event.event {
                EventType::Connected => {
                    let gamepad = gilrs.gamepad(event.id);
                    let name = gamepad.name().to_string();
                    let (vendor_id, product_id) = Self::get_vendor_product_id(&gamepad);
                    
                    let state = ControllerState {
                        id: event.id,
                        name: name.clone(),
                        is_connected: true,
                        power_info: gamepad.power_info(),
                        buttons: HashMap::new(),
                        axes: HashMap::new(),
                        vendor_id,
                        product_id,
                    };
                    controllers.insert(event.id, state);
                    events.push(ControllerEvent {
                        id: event.id,
                        event_type: ControllerEventType::Connected { name, vendor_id, product_id },
                        timestamp: std::time::Instant::now(),
                    });
                }
                EventType::Disconnected => {
                    if let Some(state) = controllers.get(&event.id) {
                        events.push(ControllerEvent {
                            id: event.id,
                            event_type: ControllerEventType::Disconnected,
                            timestamp: std::time::Instant::now(),
                        });
                    }
                    controllers.remove(&event.id);
                }
                EventType::ButtonChanged(btn, value, _code) => {
                    if let Some(state) = controllers.get_mut(&event.id) {
                        state.buttons.insert(btn, value);
                        if value > 0.5 {
                            events.push(ControllerEvent {
                                id: event.id,
                                event_type: ControllerEventType::ButtonPressed(btn),
                                timestamp: std::time::Instant::now(),
                            });
                        } else {
                            events.push(ControllerEvent {
                                id: event.id,
                                event_type: ControllerEventType::ButtonReleased(btn),
                                timestamp: std::time::Instant::now(),
                            });
                        }
                        events.push(ControllerEvent {
                            id: event.id,
                            event_type: ControllerEventType::ButtonChanged(btn, value),
                            timestamp: std::time::Instant::now(),
                        });
                    }
                }
                EventType::AxisChanged(axis, value, _code) => {
                    if let Some(state) = controllers.get_mut(&event.id) {
                        // Apply deadzone
                        let deadzone = match axis {
                            Axis::LeftStickX | Axis::LeftStickY => self.config.deadzone_left,
                            Axis::RightStickX | Axis::RightStickY => self.config.deadzone_right,
                            Axis::LeftZ | Axis::RightZ => self.config.deadzone_trigger,
                            _ => 0.0,
                        };
                        
                        let processed_value = if value.abs() < deadzone { 0.0 } else { value };
                        state.axes.insert(axis, processed_value);
                        
                        events.push(ControllerEvent {
                            id: event.id,
                            event_type: ControllerEventType::AxisChanged(axis, processed_value),
                            timestamp: std::time::Instant::now(),
                        });
                    }
                }
                _ => {}
            }
        }

        Ok(())
    }

    /// Get controller state
    pub fn get_controller(&self, id: GamepadId) -> Option<ControllerState> {
        self.controllers.lock().unwrap().get(&id).cloned()
    }

    /// Get all connected controllers
    pub fn get_all_controllers(&self) -> Vec<ControllerState> {
        self.controllers.lock().unwrap().values().cloned().collect()
    }

    /// Get first connected controller (for single-player)
    pub fn get_first_controller(&self) -> Option<ControllerState> {
        self.controllers.lock().unwrap().values().next().cloned()
    }

    /// Get pending events
    pub fn take_events(&self) -> Vec<ControllerEvent> {
        std::mem::take(&mut *self.event_buffer.lock().unwrap())
    }

    /// Vibrate controller
    pub fn vibrate(&self, id: GamepadId, left_motor: f32, right_motor: f32) -> CoreResult<()> {
        let mut gilrs = self.gilrs.lock().unwrap();
        let mut gamepad = gilrs.gamepad(id);
        let left = (left_motor * self.config.vibration_strength * 65535.0) as u16;
        let right = (right_motor * self.config.vibration_strength * 65535.0) as u16;
        // Vibration API may vary by gilrs version
        #[cfg(feature = "vibration")]
        gamepad.set_motor_speeds(left, right);
        #[cfg(not(feature = "vibration"))]
        let _ = (left, right); // suppress unused warning
        Ok(())
    }

    /// Stop vibration
    pub fn stop_vibration(&self, id: GamepadId) -> CoreResult<()> {
        self.vibrate(id, 0.0, 0.0)
    }

    /// Get vendor/product ID from gamepad
    fn get_vendor_product_id(gamepad: &gilrs::Gamepad) -> (u16, u16) {
        // gilrs doesn't expose VID/PID directly, use known mappings
        let name = gamepad.name().to_lowercase();
        
        if name.contains("xbox") {
            if name.contains("series") || name.contains("elite series 2") {
                (0x045E, 0x0B00) // Xbox Series X
            } else if name.contains("one") {
                (0x045E, 0x02D1) // Xbox One
            } else {
                (0x045E, 0x028E) // Xbox 360
            }
        } else if name.contains("dualsense") || name.contains("ps5") {
            (0x054C, 0x0CE6)
        } else if name.contains("dualshock") || name.contains("ps4") {
            (0x054C, 0x09CC)
        } else if name.contains("switch") || name.contains("pro controller") {
            (0x057E, 0x2009)
        } else {
            (0x0000, 0x0000)
        }
    }

    /// Get button mapping for LARP runtime
    pub fn get_button_mapping(&self) -> ButtonMapping {
        self.config.button_mapping.clone()
    }

    /// Apply custom button mapping
    pub fn set_button_mapping(&mut self, mapping: ButtonMapping) {
        self.config.button_mapping = mapping;
    }

    /// Check if controller is connected
    pub fn is_connected(&self, id: GamepadId) -> bool {
        self.controllers.lock().unwrap()
            .get(&id)
            .map(|s| s.is_connected)
            .unwrap_or(false)
    }

    /// Get controller count
    pub fn controller_count(&self) -> usize {
        self.controllers.lock().unwrap().len()
    }
}