// Fetch wrappers for the td3-control backend API.

import { requestAddress } from './shared/device-target.js';

const BASE = '/api';

async function request(method, path, body, signal) {
    const opts = { method, headers: { 'Content-Type': 'application/json' } };
    if (body !== undefined) opts.body = JSON.stringify(body);
    if (signal) opts.signal = signal;
    const res = await fetch(BASE + path, opts);
    const json = await res.json();
    if (!res.ok) {
        const error = new Error(json.error || `HTTP ${res.status}`);
        error.status = res.status;
        error.response = json;
        throw error;
    }
    return json;
}

// Per-step lanes travel as top-level audition fields, never inside the
// pattern: `{ stepCutoffs?: number[16], stepGates?: number[16] }`.
function applyStepLanes(body, stepLanes) {
    if (!stepLanes) return;
    if (Array.isArray(stepLanes.stepCutoffs)) body.stepCutoffs = stepLanes.stepCutoffs;
    if (Array.isArray(stepLanes.stepGates)) body.stepGates = stepLanes.stepGates;
}

export const api = {
    status:     ()      => request('GET', '/status'),
    ports:      ()      => request('GET', '/ports'),
    connect:    (body)  => request('POST', '/midi/connect', body || {}),
    disconnect: ()      => request('POST', '/midi/disconnect', {}),
    setSyncSource: (source) => request('POST', '/midi/sync-source', { source }),
    // TD-3 tuple address. Kept for callers that iterate G/P/side.
    loadPattern:(g,p,s) => request('POST', '/pattern/load', { patgroup: g, pattern: p, side: s }),
    savePattern:(g,p,s,data) => request('POST', '/pattern/save', { patgroup: g, pattern: p, side: s, data }),
    // Family-aware address: a target from shared/device-target.js (TD-3
    // tuple or Donner B1 slot). The wire body follows the target family.
    loadPatternAt:(target) => request('POST', '/pattern/load', requestAddress(target)),
    savePatternAt:(target, data) => request('POST', '/pattern/save', { ...requestAddress(target), data }),
    // payload: either { content: string, format } for text formats
    // (toml/json/steps/pat) or { bytes: number[], format } for binary
    // formats (seq/mid). Byte arrays go through JSON as plain arrays - no
    // base64 dep on either side; files are small (≤ few KB).
    importPattern:(payload) => request('POST', '/pattern/import', payload),
    // Parse a raw .sqs/.rbs byte array into a 64-slot preview grid. Each
    // non-empty slot carries its WebPattern inline so the picker can show a
    // preview, audition via playPatternPreview, and commit locally without a
    // second round-trip.
    parsePatternBank:(bytes, format) => request('POST', '/pattern/parse-bank', { bytes, format }),
    // Transient audition for a pattern that isn't backed by a library item
    // (e.g. one picked from an imported sqs/rbs bank). Uploads to the
    // scratch slot and starts the clock, mirroring bank play-item. Stop is
    // the regular /transport/stop.
    playPatternPreview:(pattern, bpm) => request(
        'POST',
        '/pattern/play-preview',
        bpm != null ? { pattern, centibpm: Math.round(bpm * 100) } : { pattern },
    ),
    // Host-sequenced, non-saving audition: plays the pattern as timed Note
    // On/Off from the host with no MIDI Start and no scratch-slot write, so
    // the device sequencer stays idle and device memory is untouched. Stop
    // is /pattern/audition/stop. `looping` defaults to true server-side.
    auditionPattern:(
        pattern,
        bpm,
        looping = true,
        targetEpochMicros = null,
        gatePercent = null,
        tripletMorphPercent = null,
        midiChannel = null,
        stepLanes = null,
    ) => {
        const body = bpm != null
            ? { pattern, centibpm: Math.round(bpm * 100), looping }
            : { pattern, looping };
        if (targetEpochMicros != null) body.targetEpochMicros = targetEpochMicros;
        if (gatePercent != null) body.gatePercent = gatePercent;
        if (tripletMorphPercent != null) body.tripletMorphPercent = tripletMorphPercent;
        if (midiChannel != null) body.midiChannel = midiChannel;
        applyStepLanes(body, stepLanes);
        return request('POST', '/pattern/audition', body);
    },
    auditionUpdate:(
        pattern,
        bpm,
        looping = true,
        expectedScheduleGeneration = null,
        gatePercent = null,
        tripletMorphPercent = null,
        midiChannel = null,
        stepLanes = null,
    ) => {
        const body = bpm != null
            ? { pattern, centibpm: Math.round(bpm * 100), looping }
            : { pattern, looping };
        if (expectedScheduleGeneration != null) {
            body.expectedScheduleGeneration = expectedScheduleGeneration;
        }
        if (gatePercent != null) body.gatePercent = gatePercent;
        if (tripletMorphPercent != null) body.tripletMorphPercent = tripletMorphPercent;
        if (midiChannel != null) body.midiChannel = midiChannel;
        applyStepLanes(body, stepLanes);
        return request('POST', '/pattern/audition/update', body);
    },
    auditionQueueNextCycle:(
        pattern,
        bpm,
        looping = true,
        expectedScheduleGeneration = null,
        gatePercent = null,
        tripletMorphPercent = null,
        midiChannel = null,
        stepLanes = null,
    ) => {
        const body = bpm != null
            ? { pattern, centibpm: Math.round(bpm * 100), looping }
            : { pattern, looping };
        if (expectedScheduleGeneration != null) {
            body.expectedScheduleGeneration = expectedScheduleGeneration;
        }
        if (gatePercent != null) body.gatePercent = gatePercent;
        if (tripletMorphPercent != null) body.tripletMorphPercent = tripletMorphPercent;
        if (midiChannel != null) body.midiChannel = midiChannel;
        applyStepLanes(body, stepLanes);
        return request('POST', '/pattern/audition/queue-next-cycle', body);
    },
    auditionStop: () => request('POST', '/pattern/audition/stop', {}),
    // MIDI-independent triplet morph plan for one canonical pattern. The
    // response caches per exact canonical source identity; the UI only
    // interpolates the returned rational offsets visually.
    tripletMorphPlan:(pattern) => request('POST', '/pattern/triplet-morph/plan', { pattern }),
    exportPool:(patterns) => request('POST', '/pattern/export-pool', { patterns }),
    exportPattern: async (pattern, format, extra = {}) => {
        const res = await fetch(BASE + '/pattern/export', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ pattern, format, ...extra }),
        });
        if (!res.ok) {
            let msg = `HTTP ${res.status}`;
            try { const j = await res.json(); if (j && j.error) msg = j.error; } catch (_) {}
            throw new Error(msg);
        }
        return await res.blob();
    },
    // `triplet` names the geometry of the pattern in the scratch slot so a
    // device whose wire clock depends on it (Donner B1) runs the right
    // ratio. Omitted means straight.
    transportStart:(bpm, targetEpochMicros = null, triplet = null)=> {
        const body = { centibpm: Math.round(bpm * 100) };
        if (targetEpochMicros != null) body.targetEpochMicros = targetEpochMicros;
        if (triplet != null) body.triplet = !!triplet;
        return request('POST', '/transport/start', body);
    },
    transportStop: ()   => request('POST', '/transport/stop', {}),
    transportBpm:  (bpm)=> request('POST', '/transport/bpm', { centibpm: Math.round(bpm * 100) }),
    transportWrapPulse: (body, signal) => request('POST', '/transport/wrap-pulse', body, signal),
    notePreview:   (note, transpose, accent, midiChannel = null) => {
        const body = { note, transpose, accent };
        if (midiChannel != null) body.midiChannel = midiChannel;
        return request('POST', '/note/preview', body);
    },
    // TD-3-MO device controls: CC 74 (0-127) and 14-bit Pitch Bend
    // (0-16383, center 8192). The server rejects both for any other
    // device. An omitted channel means the configured device channel.
    filterCutoff: (value, midiChannel = null) => {
        const body = { value };
        if (midiChannel != null) body.midiChannel = midiChannel;
        return request('POST', '/device/filter-cutoff', body);
    },
    pitchBend: (value, midiChannel = null) => {
        const body = { value };
        if (midiChannel != null) body.midiChannel = midiChannel;
        return request('POST', '/device/pitch-bend', body);
    },
    // LIVE per-step cutoff lane for the clock thread. `cutoffs` is 16
    // values or null (timing only); `atCycleBoundary` defers the switch
    // to the next pattern wrap.
    transportStepLane: ({ cutoffs, activeSteps, triplet, midiChannel = null, atCycleBoundary = false }) => {
        const body = { cutoffs, activeSteps, triplet, atCycleBoundary };
        if (midiChannel != null) body.midiChannel = midiChannel;
        return request('POST', '/transport/step-lane', body);
    },
    getKeyboardConfig: () => request('GET', '/config/keyboard'),
    saveKeyboardConfig: (config) => request('POST', '/config/keyboard', config),
    getScalesConfig: () => request('GET', '/config/scales'),
    saveScalesConfig: (config) => request('POST', '/config/scales', config),
    getProgressionConfig: () => request('GET', '/config/progression'),
    saveProgressionConfig: (config) => request('POST', '/config/progression', config),
    getHarmonyConfig: async () => {
        const res = await fetch('/config/harmony-config.json');
        if (!res.ok) throw new Error(`HTTP ${res.status} loading harmony-config.json`);
        return res.json();
    },
    getScratchPattern: () => request('GET', '/scratch-pattern'),
    getEnvConfig: () => request('GET', '/config/env'),
    exportProgressionPackage: (payload) => request('POST', '/progression/export-package', payload),
    appendControlQueue: (patterns) => request('POST', '/control/queue/append', { patterns }),
    consumeControlQueue: () => request('GET', '/control/queue/consume'),
    remoteSyncRelay: (body) => request('POST', '/remote-sync/relay', body),
    remoteSyncProbe: (body) => request('POST', '/remote-sync/probe', body),
    remoteSyncPoll: () => request('GET', '/remote-sync/poll'),
};
