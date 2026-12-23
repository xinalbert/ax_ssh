use anyhow::{Context, Result, ensure};
use axssh_config::config::{
    ForwardingPreset, MAX_FORWARDING_HISTORY, SessionProfile, SessionStore,
};
use axssh_transport::ssh::{ForwardListener, ForwardRule, ForwardTarget};
use uuid::Uuid;

pub(crate) fn parse_forwarding_preset(preset: &ForwardingPreset) -> Result<ForwardRule> {
    preset.validate()?;
    let rule = parse_forward(&preset.listen, &preset.target, preset.mode.as_setting())?;
    rule.validate()?;
    Ok(rule)
}

pub(crate) fn parse_forward(listen: &str, target: &str, mode: &str) -> Result<ForwardRule> {
    if mode == "dynamic" {
        return Ok(ForwardRule::Dynamic {
            port: listen.parse().context("invalid SOCKS5 port")?,
        });
    }
    let listen = if listen.starts_with('/') {
        ForwardListener::UnixSocket(listen.to_owned())
    } else {
        ForwardListener::Tcp(
            listen
                .parse()
                .context("enter a listening port or an absolute socket path")?,
        )
    };
    let target = if target.starts_with('/') {
        ForwardTarget::UnixSocket(target.to_owned())
    } else {
        let (host, port) = target
            .rsplit_once(':')
            .context("enter a destination as host:port or an absolute socket path")?;
        let host = if let Some(ipv6) = host
            .strip_prefix('[')
            .and_then(|part| part.strip_suffix(']'))
        {
            ipv6.parse::<std::net::Ipv6Addr>()
                .context("invalid bracketed IPv6 destination")?
                .to_string()
        } else {
            anyhow::ensure!(
                !host.contains([':', '[', ']']),
                "enclose the IPv6 destination in brackets"
            );
            host.to_owned()
        };
        ForwardTarget::Tcp {
            host,
            port: port.parse().context("invalid destination port")?,
        }
    };
    match mode {
        "local" => Ok(ForwardRule::Local { listen, target }),
        "remote" => Ok(ForwardRule::Remote { listen, target }),
        _ => anyhow::bail!("unknown forwarding mode"),
    }
}

pub(crate) fn save(
    store: &mut SessionStore,
    profile_id: Uuid,
    original: Option<&ForwardingPreset>,
    replacement: Option<ForwardingPreset>,
) -> Result<()> {
    let parsed = replacement
        .as_ref()
        .map(parse_forwarding_preset)
        .transpose()?;
    let history = &mut store
        .sessions
        .iter_mut()
        .find(|profile| profile.id == profile_id)
        .and_then(SessionProfile::ssh_mut)
        .context("saved SSH server not found")?
        .forwarding_history;
    let existing = original
        .map(|original| {
            history
                .iter()
                .position(|preset| preset == original)
                .context("forwarding rule changed; reopen the rule and try again")
        })
        .transpose()?;
    if let Some(replacement) = replacement {
        ensure!(
            !history.iter().enumerate().any(|(index, preset)| {
                Some(index) != existing
                    && (preset.same_endpoints(&replacement)
                        || parse_forwarding_preset(preset).ok().as_ref() == parsed.as_ref())
            }),
            "this server already has the same forwarding rule"
        );
        if let Some(index) = existing {
            history[index] = replacement;
        } else {
            ensure!(
                history.len() < MAX_FORWARDING_HISTORY,
                "this server already has {MAX_FORWARDING_HISTORY} saved forwarding rules"
            );
            history.push(replacement);
        }
    } else if let Some(index) = existing {
        history.remove(index);
    }
    Ok(())
}
