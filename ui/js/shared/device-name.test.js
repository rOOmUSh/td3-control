// Usage: node ui/js/shared/device-name.test.js

import { deviceFamily, deviceName, noteDeviceStatus, resetDeviceName } from './device-name.js';

let passed = 0;
let failed = 0;

function assert(condition, message) {
    if (!condition) {
        console.error(`  FAIL: ${message}`);
        failed += 1;
        return;
    }
    passed += 1;
}

function test(name, fn) {
    try {
        resetDeviceName();
        fn();
        console.log(`  ok: ${name}`);
    } catch (error) {
        console.error(`  FAIL: ${name}: ${error.stack || error.message}`);
        failed += 1;
    }
}

test('before any reply the name is the TD-3 family name', () => {
    assert(deviceName() === 'TD-3', deviceName());
    assert(deviceFamily() === 'td3', deviceFamily());
});

test('a disconnected b1 status names the family', () => {
    noteDeviceStatus({ connected: false, device_family: 'b1' });
    assert(deviceName() === 'Donner B1', deviceName());
});

test('a connected reply uses the reported product with the TD-3-MO rule', () => {
    noteDeviceStatus({ connected: true, product_name: 'TD-3', firmware: '2.0.1', device_family: 'td3' });
    assert(deviceName() === 'TD-3-MO', deviceName());
    noteDeviceStatus({ connected: true, product_name: 'TD-3', firmware: '1.3.7', device_family: 'td3' });
    assert(deviceName() === 'TD-3', deviceName());
});

test('a Donner B1 keeps its reported name on any firmware', () => {
    noteDeviceStatus({ connected: true, product_name: 'Donner B1', firmware: '2.5.0', device_family: 'b1' });
    assert(deviceName() === 'Donner B1', deviceName());
});

test('missing fields keep the last known values', () => {
    noteDeviceStatus({ connected: true, product_name: 'Donner B1', firmware: '1.1.2', device_family: 'b1' });
    noteDeviceStatus({ connected: true });
    assert(deviceName() === 'Donner B1', deviceName());
    noteDeviceStatus(null);
    assert(deviceName() === 'Donner B1', 'null ignored');
});

console.log(`\n${passed} passed, ${failed} failed`);
if (failed > 0) process.exit(1);
