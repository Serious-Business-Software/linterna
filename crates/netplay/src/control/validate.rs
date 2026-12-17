//! Protocol-invariant validation for reliable control messages (rules 27, 27a, 36).

use super::{ControlError, ControlMessage, MAX_INPUT_REPLY_TICKS, MAX_RECORD_DIGEST_BLOCKS};

pub(super) fn validate_control(msg: &ControlMessage) -> Result<(), ControlError> {
    match msg {
        ControlMessage::Welcome { roster, start, .. } => {
            roster
                .validate()
                .map_err(|_| ControlError::Invalid("invalid Roster in Welcome"))?;
            if let Some(s) = start {
                s.validate()
                    .map_err(|_| ControlError::Invalid("invalid MatchStart in Welcome"))?;
            }
        }
        ControlMessage::MatchStart(start) | ControlMessage::SpectateAccept { start, .. } => {
            start
                .validate()
                .map_err(|_| ControlError::Invalid("invalid MatchStart"))?;
        }
        ControlMessage::Ready { rtt_ms, .. }
            if rtt_ms.len() > 4
                || rtt_ms.iter().any(|(p, _)| p.is_reserved())
                || rtt_ms
                    .iter()
                    .enumerate()
                    .any(|(i, (p, _))| rtt_ms[..i].iter().any(|(q, _)| q == p)) =>
        {
            return Err(ControlError::Invalid(
                "invalid, reserved, or duplicate PeerId in Ready",
            ));
        }
        ControlMessage::Seat { slots, roster, .. } => {
            if *slots == 0 || (slots & !0b1111) != 0 {
                return Err(ControlError::Invalid(
                    "Seat slots mask must be non-zero in 0..4",
                ));
            }
            roster
                .validate()
                .map_err(|_| ControlError::Invalid("invalid Roster in Seat"))?;
        }
        ControlMessage::DropSuspect { peer, .. } if peer.is_reserved() => {
            return Err(ControlError::Invalid("reserved PeerId in DropSuspect"));
        }
        ControlMessage::DropQuery { peers, .. }
            if peers.is_empty()
                || peers.len() > 4
                || peers.iter().any(|p| p.is_reserved())
                || peers
                    .iter()
                    .enumerate()
                    .any(|(i, p)| peers[..i].contains(p)) =>
        {
            return Err(ControlError::Invalid("invalid DropQuery peers list"));
        }
        ControlMessage::DropReply { held, .. } => {
            let mut seen = 0u8;
            if held.len() > 4 {
                return Err(ControlError::Invalid("too many slots in DropReply"));
            }
            for &(s, _) in held {
                if s >= 4 || (seen & (1 << s)) != 0 {
                    return Err(ControlError::Invalid(
                        "invalid or duplicate slot in DropReply",
                    ));
                }
                seen |= 1 << s;
            }
        }
        ControlMessage::DropAt { slots, ticks, .. } => {
            if *slots == 0 || (slots & !0b1111) != 0 || ticks.len() > 4 {
                return Err(ControlError::Invalid("invalid DropAt slots or ticks"));
            }
            let mut mask = 0u8;
            for &(s, _) in ticks {
                if s >= 4 || (mask & (1 << s)) != 0 {
                    return Err(ControlError::Invalid("invalid or duplicate slot in DropAt"));
                }
                mask |= 1 << s;
            }
            if mask != *slots {
                return Err(ControlError::Invalid(
                    "DropAt ticks do not match slots mask",
                ));
            }
        }
        ControlMessage::InputRequest {
            slot,
            from_tick,
            to_tick,
        } if *slot >= 4 || from_tick > to_tick => {
            return Err(ControlError::Invalid("invalid InputRequest range or slot"));
        }
        ControlMessage::RecordDigest { blocks } if blocks.len() > MAX_RECORD_DIGEST_BLOCKS => {
            return Err(ControlError::Invalid("RecordDigest blocks exceed cap"));
        }
        ControlMessage::InputReply {
            slot,
            first_tick,
            inputs,
        } => {
            let overflow = !inputs.is_empty()
                && u32::try_from(inputs.len() - 1)
                    .ok()
                    .and_then(|d| first_tick.checked_add(d))
                    .is_none();
            if *slot >= 4
                || inputs.len() > MAX_INPUT_REPLY_TICKS
                || overflow
                || inputs.iter().any(|i| *i != i.clamped())
            {
                return Err(ControlError::Invalid(
                    "invalid slot, tick overflow, or uncanonical InputReply",
                ));
            }
        }
        ControlMessage::SpectateRequest { joining } if *joining > 4 => {
            return Err(ControlError::Invalid("SpectateRequest joining exceeds 4"));
        }
        ControlMessage::JoinRequest { slots, token } => {
            let ok = match token {
                Some(_) => *slots != 0 && (*slots & !0b1111) == 0,
                None => (1..=4).contains(slots),
            };
            if !ok {
                return Err(ControlError::Invalid("invalid JoinRequest slots"));
            }
        }
        ControlMessage::JoinAt { slots, peer, .. }
            if *slots == 0 || (slots & !0b1111) != 0 || peer.is_reserved() =>
        {
            return Err(ControlError::Invalid("invalid JoinAt slots or peer"));
        }
        _ => {}
    }
    Ok(())
}
