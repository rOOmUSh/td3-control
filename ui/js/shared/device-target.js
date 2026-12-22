// Family-aware device pattern targets.
//
// A target names one physical pattern slot on the connected device. The
// TD-3 uses a group / pattern / side tuple; the Donner B1 uses one slot
// number 1..128. Every request that addresses device memory goes through
// `requestAddress` so the wire shape follows the family, and every label
// the user sees goes through `targetLabel`.
//
// Pure module: no DOM, no state imports.

export const FAMILY_TD3 = 'td3';
export const FAMILY_B1 = 'b1';
export const B1_SLOT_COUNT = 128;

/** Family label shown to the user. */
export function familyDisplayName(family) {
    return family === FAMILY_B1 ? 'Donner B1' : 'TD-3';
}

/** Normalise an unknown family string to `td3` or `b1`. */
export function normaliseFamily(family) {
    return family === FAMILY_B1 ? FAMILY_B1 : FAMILY_TD3;
}

/** True when the target addresses a Donner B1 slot. */
export function isB1Target(target) {
    return !!target && target.family === FAMILY_B1;
}

/** Build a TD-3 target. Group 1..4, pattern 1..8, side 'A' or 'B'. */
export function td3Target(group, pattern, side, label) {
    return {
        family: FAMILY_TD3,
        group,
        pattern,
        side,
        label: label || `G${group}-P${pattern}${side}`,
    };
}

/** Build a Donner B1 target from a slot number 1..128. */
export function b1Target(slot, label) {
    return {
        family: FAMILY_B1,
        b1Slot: slot,
        label: label || b1SlotLabel(slot),
    };
}

/** `B1-042` style label for a slot number. */
export function b1SlotLabel(slot) {
    return `B1-${String(slot).padStart(3, '0')}`;
}

/** True when `slot` is a valid Donner B1 slot number. */
export function isValidB1Slot(slot) {
    return Number.isInteger(slot) && slot >= 1 && slot <= B1_SLOT_COUNT;
}

/**
 * Target described by `GET /api/scratch-pattern`. Older servers omit
 * `device_family` and are treated as TD-3.
 */
export function targetFromScratchResponse(res) {
    if (res && res.device_family === FAMILY_B1) {
        return b1Target(res.b1_slot, res.label);
    }
    return td3Target(res.patgroup, res.pattern, res.side, res.label);
}

/**
 * Request body fragment for `/api/pattern/load` and `/api/pattern/save`.
 * A target without a family is a legacy `{group, pattern, side}` object
 * and is treated as TD-3.
 */
export function requestAddress(target) {
    if (isB1Target(target)) {
        return { b1_slot: target.b1Slot };
    }
    return { patgroup: target.group, pattern: target.pattern, side: target.side };
}

/** Human label for any target, including legacy tuple objects. */
export function targetLabel(target) {
    if (!target) return '';
    if (target.label) return target.label;
    if (isB1Target(target)) return b1SlotLabel(target.b1Slot);
    return `G${target.group}-P${target.pattern}${target.side}`;
}

/** True when two targets address the same slot. */
export function sameTarget(a, b) {
    if (!a || !b) return false;
    if (isB1Target(a) || isB1Target(b)) {
        return isB1Target(a) && isB1Target(b) && a.b1Slot === b.b1Slot;
    }
    return a.group === b.group && a.pattern === b.pattern && a.side === b.side;
}
