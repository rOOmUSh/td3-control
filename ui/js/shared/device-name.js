// The name of the connected device, for titles, tooltips and status lines.
//
// Fed from every /api/status and /api/midi/connect reply. Returns the model
// label the top bar shows (TD-3, TD-3-MO, Donner B1) and, before any reply
// has arrived, the display name of the configured family.

import { deviceLabel } from './device-label.js';
import { familyDisplayName, normaliseFamily } from './device-target.js';

let current = {
    productName: '',
    firmware: '',
    family: 'td3',
    connected: false,
};
const listeners = new Set();

/** Run `fn` whenever the computed device name changes. Returns an unsubscribe. */
export function onDeviceNameChange(fn) {
    listeners.add(fn);
    return () => listeners.delete(fn);
}

/** Record a status or connect reply. Missing fields keep their last value. */
export function noteDeviceStatus(res) {
    if (!res || typeof res !== 'object') return;
    const before = deviceName();
    current = {
        productName: typeof res.product_name === 'string' && res.product_name
            ? res.product_name
            : current.productName,
        firmware: typeof res.firmware === 'string' && res.firmware ? res.firmware : current.firmware,
        family: normaliseFamily(res.device_family || current.family),
        connected: res.connected === undefined ? current.connected : !!res.connected,
    };
    if (deviceName() !== before) {
        for (const fn of listeners) fn(deviceName());
    }
}

/** Model name: reported product (with the TD-3-MO rule) or the family name. */
export function deviceName() {
    const name = deviceLabel(current.productName, current.firmware, current.family);
    return name || familyDisplayName(current.family);
}

/** Family of the configured or connected device. */
export function deviceFamily() {
    return current.family;
}

/** Test hook: forget everything recorded so far. */
export function resetDeviceName() {
    current = { productName: '', firmware: '', family: 'td3', connected: false };
    listeners.clear();
}
