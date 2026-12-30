//! Which server the login screen logs in to and which channels it has: the old client's `serverinfo.py`.
//!
//! The list is a small text file of `key = value` lines (`#` starts a comment). One is built into the client
//! (`app/servers.conf`); a file of the same form beside the player's settings takes its place. Unlike the settings the
//! list is read strictly: with a mistake in it nobody could log in, so the mistake is told.

use anyhow::{Context, Result, bail};

use super::network::ServerAddress;

/// The list that is used unless the player has one.
const BUILT_IN_LIST: &str = include_str!("../../servers.conf");

/// A channel: the same world once more, on cores of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    /// The server's number of the channel; it is what the settings remember.
    pub number: u8,
    pub name: String,
    /// The port of the channel's first core, where a login enters the channel.
    pub port: u16,
}

/// What the command line says about the server instead of the list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddressOverrides {
    pub host: Option<String>,
    pub auth_port: Option<u16>,
    pub channel_port: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerList {
    pub server_name: String,
    pub host: String,
    pub auth_port: u16,
    /// Never empty.
    pub channels: Vec<Channel>,
}

impl ServerList {
    /// The list built into the client.
    pub fn built_in() -> Self {
        Self::parse(BUILT_IN_LIST).expect("the built-in server list is read by a test")
    }

    pub fn parse(text: &str) -> Result<Self> {
        let (mut server_name, mut host, mut auth_port, mut channels) = (None, None, None, Vec::<Channel>::new());
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let (key, value) = line.split_once('=').map(|(key, value)| (key.trim(), value.trim())).with_context(|| format!("`anahtar = değer` biçiminde olmayan satır: {line}"))?;
            match key {
                "name" => server_name = Some(value.to_owned()),
                "host" => host = Some(value.to_owned()),
                "auth-port" => auth_port = Some(value.parse().with_context(|| format!("auth-port bir port numarası olmalı: {value}"))?),
                "channel" => {
                    let channel = Self::parse_channel(value).with_context(|| format!("kanal `numara port ad` biçiminde olmalı: {value}"))?;
                    if channels.iter().any(|other| other.number == channel.number) {
                        bail!("kanal {} iki kez yazılmış", channel.number);
                    }
                    channels.push(channel);
                }
                _ => bail!("bilinmeyen anahtar: {key}"),
            }
        }
        if channels.is_empty() {
            bail!("listede hiç kanal yok");
        }
        Ok(Self { server_name: server_name.context("name satırı yok")?, host: host.context("host satırı yok")?, auth_port: auth_port.context("auth-port satırı yok")?, channels })
    }

    fn parse_channel(value: &str) -> Option<Channel> {
        let (number, rest) = value.split_once(char::is_whitespace)?;
        let (port, name) = rest.trim_start().split_once(char::is_whitespace)?;
        Some(Channel { number: number.parse().ok()?, port: port.parse().ok()?, name: name.trim().to_owned() })
    }

    /// Puts what the command line says over the list. Returns the index of the channel it asks for, if it asks for one;
    /// a port no channel of the list has becomes a channel of its own.
    pub fn apply(&mut self, overrides: &AddressOverrides) -> Option<usize> {
        if let Some(host) = &overrides.host {
            self.host.clone_from(host);
        }
        self.auth_port = overrides.auth_port.unwrap_or(self.auth_port);
        let port = overrides.channel_port?;
        Some(self.channels.iter().position(|channel| channel.port == port).unwrap_or_else(|| {
            // Zero is no channel's number, so the settings never lead back to this one.
            self.channels.push(Channel { number: 0, name: format!("Port {port}"), port });
            self.channels.len() - 1
        }))
    }

    /// The index of the channel with this number.
    pub fn index_of(&self, channel_number: u8) -> Option<usize> {
        self.channels.iter().position(|channel| channel.number == channel_number)
    }

    /// Where a login on the channel with this index goes.
    pub fn address_of(&self, channel_index: usize) -> Option<ServerAddress> {
        self.channels.get(channel_index).map(|channel| ServerAddress { host: self.host.clone(), auth_port: self.auth_port, channel_port: channel.port })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/server_list.rs"]
mod tests;
