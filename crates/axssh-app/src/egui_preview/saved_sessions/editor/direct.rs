use std::borrow::Cow;

use anyhow::{Context, Result};
use axssh_config::config::{
    ConnectionProfile, MAX_HOST_CHARS, SerialConfig, SerialDataBits, SerialFlowControl,
    SerialParity, SerialStopBits, SessionProfile, SessionProtocol, TelnetConfig,
};
use axssh_transport::serial::SerialPortDescriptor;
use eframe::egui;

use crate::egui_preview::i18n::Localizer;

use super::field;

pub(super) enum DirectEditor {
    Telnet { host: String, port: String },
    Serial(Box<SerialEditor>),
}

pub(super) struct SerialEditor {
    config: SerialConfig,
    baud: String,
    pub(super) ports: Vec<SerialPortDescriptor>,
}

impl DirectEditor {
    pub(super) fn new(protocol: SessionProtocol) -> Option<Self> {
        match protocol {
            SessionProtocol::Ssh => None,
            SessionProtocol::Telnet => Some(Self::Telnet {
                host: String::new(),
                port: "23".into(),
            }),
            SessionProtocol::Serial => Some(Self::serial(SerialConfig::default())),
        }
    }

    pub(super) fn from_profile(profile: &SessionProfile) -> Option<Self> {
        match &profile.connection {
            ConnectionProfile::Ssh(_) => None,
            ConnectionProfile::Telnet(telnet) => Some(Self::Telnet {
                host: telnet.host.clone(),
                port: telnet.port.to_string(),
            }),
            ConnectionProfile::Serial(serial) => Some(Self::serial(serial.clone())),
        }
    }

    fn serial(config: SerialConfig) -> Self {
        Self::Serial(Box::new(SerialEditor {
            baud: config.baud_rate.to_string(),
            config,
            ports: Vec::new(),
        }))
    }

    pub(super) fn fields(&mut self, ui: &mut egui::Ui, locale: &Localizer) -> bool {
        match self {
            Self::Telnet { host, port } => {
                ui.label(locale.text("saved-telnet-cleartext"));
                field(ui, &locale.text("saved-host"), host, MAX_HOST_CHARS);
                field(ui, &locale.text("saved-port"), port, 5);
                false
            }
            Self::Serial(serial) => serial.fields(ui, locale),
        }
    }

    pub(super) fn connection(&self) -> Result<ConnectionProfile> {
        Ok(match self {
            Self::Telnet { host, port } => ConnectionProfile::Telnet(TelnetConfig {
                host: host.trim().to_owned(),
                port: port
                    .trim()
                    .parse()
                    .context("port must be between 1 and 65535")?,
            }),
            Self::Serial(serial) => {
                let mut config = serial.config.clone();
                config.port_name = config.port_name.trim().to_owned();
                config.baud_rate = serial
                    .baud
                    .trim()
                    .parse()
                    .context("invalid serial baud rate")?;
                ConnectionProfile::Serial(config)
            }
        })
    }
}

impl SerialEditor {
    fn fields(&mut self, ui: &mut egui::Ui, locale: &Localizer) -> bool {
        let config = &mut self.config;
        if field(
            ui,
            &locale.text("saved-serial-port"),
            &mut config.port_name,
            512,
        )
        .changed()
        {
            config.usb_vendor_id = None;
            config.usb_product_id = None;
            config.usb_serial_number = None;
        }
        let label = locale.text("saved-serial-discover");
        let refresh = ui.button(label).clicked();
        if !self.ports.is_empty() {
            egui::ComboBox::from_id_salt("discovered-serial-ports")
                .selected_text(locale.text("saved-serial-select"))
                .show_ui(ui, |ui| {
                    for port in &self.ports {
                        if ui
                            .selectable_label(config.port_name == port.port_name, &port.port_name)
                            .clicked()
                        {
                            port.apply_identity_to(config);
                        }
                    }
                });
        }
        field(ui, &locale.text("saved-serial-baud"), &mut self.baud, 8);
        choice(
            ui,
            locale,
            "saved-serial-data-bits",
            &mut config.data_bits,
            [
                (SerialDataBits::Five, "5"),
                (SerialDataBits::Six, "6"),
                (SerialDataBits::Seven, "7"),
                (SerialDataBits::Eight, "8"),
            ],
        );
        choice(
            ui,
            locale,
            "saved-serial-stop-bits",
            &mut config.stop_bits,
            [(SerialStopBits::One, "1"), (SerialStopBits::Two, "2")],
        );
        choice(
            ui,
            locale,
            "saved-serial-parity",
            &mut config.parity,
            [
                (SerialParity::None, "saved-serial-none"),
                (SerialParity::Odd, "saved-serial-odd"),
                (SerialParity::Even, "saved-serial-even"),
            ],
        );
        choice(
            ui,
            locale,
            "saved-serial-flow",
            &mut config.flow_control,
            [
                (SerialFlowControl::None, "saved-serial-none"),
                (SerialFlowControl::Software, "saved-serial-software"),
                (SerialFlowControl::Hardware, "saved-serial-hardware"),
            ],
        );
        refresh
    }
}

fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    locale: &Localizer,
    label: &'static str,
    value: &mut T,
    options: impl AsRef<[(T, &'static str)]>,
) {
    let label_response = ui.label(locale.text(label));
    let options = options.as_ref();
    let selected = options
        .iter()
        .find(|(option, _)| *value == *option)
        .map(|(_, key)| *key);
    egui::ComboBox::from_id_salt(label)
        .selected_text(selected.map(|key| locale.text(key)).unwrap_or_default())
        .show_ui(ui, |ui| {
            for &(option, key) in options {
                ui.selectable_value(value, option, locale.text(key));
            }
        })
        .response
        .labelled_by(label_response.id);
}

pub(super) fn protocol_label(locale: &Localizer, protocol: SessionProtocol) -> Cow<'_, str> {
    match protocol {
        SessionProtocol::Ssh => Cow::Borrowed("SSH"),
        SessionProtocol::Telnet => Cow::Borrowed("Telnet"),
        SessionProtocol::Serial => locale.text("saved-serial-protocol"),
    }
}
