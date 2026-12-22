// Usage: node ui/js/shared/device-target.test.js

import {
    B1_SLOT_COUNT,
    b1SlotLabel,
    b1Target,
    familyDisplayName,
    isB1Target,
    isValidB1Slot,
    normaliseFamily,
    requestAddress,
    sameTarget,
    targetFromScratchResponse,
    targetLabel,
    td3Target,
} from './device-target.js';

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
        fn();
        console.log(`  ok: ${name}`);
    } catch (error) {
        console.error(`  FAIL: ${name}: ${error.stack || error.message}`);
        failed += 1;
    }
}

test('td3 target carries the tuple and a dashed label', () => {
    const t = td3Target(2, 7, 'B');
    assert(t.family === 'td3', 'family');
    assert(t.group === 2 && t.pattern === 7 && t.side === 'B', 'tuple');
    assert(t.label === 'G2-P7B', `label ${t.label}`);
    assert(!isB1Target(t), 'not b1');
});

test('b1 target carries the slot and a zero-padded label', () => {
    const t = b1Target(42);
    assert(t.family === 'b1', 'family');
    assert(t.b1Slot === 42, 'slot');
    assert(t.label === 'B1-042', `label ${t.label}`);
    assert(isB1Target(t), 'is b1');
    assert(b1SlotLabel(128) === 'B1-128', 'label 128');
    assert(b1SlotLabel(1) === 'B1-001', 'label 1');
});

test('request address follows the family', () => {
    assert(JSON.stringify(requestAddress(td3Target(1, 4, 'A')))
        === JSON.stringify({ patgroup: 1, pattern: 4, side: 'A' }), 'td3 body');
    assert(JSON.stringify(requestAddress(b1Target(128)))
        === JSON.stringify({ b1_slot: 128 }), 'b1 body');
});

test('legacy tuple objects without a family are TD-3 addresses', () => {
    const legacy = { group: 3, pattern: 8, side: 'B' };
    assert(JSON.stringify(requestAddress(legacy))
        === JSON.stringify({ patgroup: 3, pattern: 8, side: 'B' }), 'legacy body');
    assert(targetLabel(legacy) === 'G3-P8B', 'legacy label');
    assert(!isB1Target(legacy), 'legacy is not b1');
});

test('scratch response maps to a target by device_family', () => {
    const td3 = targetFromScratchResponse({ patgroup: 1, pattern: 1, side: 'A', label: 'G1-P1A' });
    assert(td3.family === 'td3' && td3.label === 'G1-P1A', 'td3 scratch');
    const b1 = targetFromScratchResponse({
        patgroup: 1, pattern: 1, side: 'A', label: 'B1-128', device_family: 'b1', b1_slot: 128,
    });
    assert(b1.family === 'b1' && b1.b1Slot === 128 && b1.label === 'B1-128', 'b1 scratch');
    assert(JSON.stringify(requestAddress(b1)) === JSON.stringify({ b1_slot: 128 }), 'b1 scratch body');
});

test('slot validation and family helpers', () => {
    assert(isValidB1Slot(1) && isValidB1Slot(128), 'bounds valid');
    assert(!isValidB1Slot(0) && !isValidB1Slot(129) && !isValidB1Slot(1.5) && !isValidB1Slot('5'), 'bounds invalid');
    assert(B1_SLOT_COUNT === 128, 'count');
    assert(familyDisplayName('b1') === 'Donner B1' && familyDisplayName('td3') === 'TD-3', 'names');
    assert(normaliseFamily('b1') === 'b1' && normaliseFamily(undefined) === 'td3' && normaliseFamily('x') === 'td3', 'normalise');
});

test('sameTarget compares within one family only', () => {
    assert(sameTarget(td3Target(1, 2, 'A'), { group: 1, pattern: 2, side: 'A' }), 'td3 equal');
    assert(!sameTarget(td3Target(1, 2, 'A'), td3Target(1, 2, 'B')), 'td3 differ');
    assert(sameTarget(b1Target(5), b1Target(5)), 'b1 equal');
    assert(!sameTarget(b1Target(5), b1Target(6)), 'b1 differ');
    assert(!sameTarget(b1Target(5), td3Target(1, 5, 'A')), 'cross family');
    assert(!sameTarget(null, b1Target(5)), 'null');
});

console.log(`\n${passed} passed, ${failed} failed`);
if (failed > 0) process.exit(1);
