use crate::device_protocol::{DeviceFamily, DeviceTarget, TargetError};

#[test]
fn family_parses_wire_names_and_aliases() {
    assert_eq!(DeviceFamily::parse("td3"), Ok(DeviceFamily::Td3));
    assert_eq!(DeviceFamily::parse(" TD-3 "), Ok(DeviceFamily::Td3));
    assert_eq!(DeviceFamily::parse("b1"), Ok(DeviceFamily::DonnerB1));
    assert_eq!(DeviceFamily::parse("Donner-B1"), Ok(DeviceFamily::DonnerB1));
    assert_eq!(DeviceFamily::parse("donner b1"), Ok(DeviceFamily::DonnerB1));
    assert!(DeviceFamily::parse("").is_err());
    assert!(DeviceFamily::parse("tb-303").is_err());
}

#[test]
fn family_wire_name_round_trips() {
    for family in [DeviceFamily::Td3, DeviceFamily::DonnerB1] {
        assert_eq!(DeviceFamily::parse(family.wire_name()), Ok(family));
        assert_eq!(family.to_string(), family.wire_name());
    }
}

#[test]
fn family_defaults_to_td3() {
    assert_eq!(DeviceFamily::default(), DeviceFamily::Td3);
    assert_eq!(DeviceFamily::Td3.physical_slot_count(), 64);
    assert_eq!(DeviceFamily::DonnerB1.physical_slot_count(), 128);
}

#[test]
fn b1_slot_boundaries() {
    assert_eq!(
        DeviceTarget::b1_slot(1),
        Ok(DeviceTarget::DonnerB1 { block: 0 })
    );
    assert_eq!(
        DeviceTarget::b1_slot(128),
        Ok(DeviceTarget::DonnerB1 { block: 127 })
    );
    assert_eq!(
        DeviceTarget::b1_slot(0),
        Err(TargetError::B1SlotOutOfRange { slot: 0 })
    );
    assert_eq!(
        DeviceTarget::b1_slot(129),
        Err(TargetError::B1SlotOutOfRange { slot: 129 })
    );
}

#[test]
fn b1_block_boundaries() {
    for block in [0_u32, 1, 126, 127] {
        assert_eq!(
            DeviceTarget::b1_block(0, block),
            Ok(DeviceTarget::DonnerB1 { block: block as u8 })
        );
    }
    assert_eq!(
        DeviceTarget::b1_block(0, 128),
        Err(TargetError::B1BlockOutOfRange { block: 128 })
    );
    assert_eq!(
        DeviceTarget::b1_block(1, 0),
        Err(TargetError::B1BankUnsupported { bank: 1 })
    );
}

#[test]
fn td3_tuple_boundaries_unchanged() {
    assert!(DeviceTarget::td3(0, 0, 0).is_ok());
    assert!(DeviceTarget::td3(3, 7, 1).is_ok());
    assert_eq!(
        DeviceTarget::td3(4, 0, 0),
        Err(TargetError::Td3AddressOutOfRange {
            patgroup: 4,
            slot: 0,
            side: 0
        })
    );
    assert!(DeviceTarget::td3(0, 8, 0).is_err());
    assert!(DeviceTarget::td3(0, 0, 2).is_err());
}

#[test]
fn cross_family_target_is_rejected() {
    let b1 = DeviceTarget::b1_slot(5).unwrap();
    let td3 = DeviceTarget::td3(0, 0, 0).unwrap();
    assert_eq!(b1.require_family(DeviceFamily::DonnerB1), Ok(()));
    assert_eq!(
        b1.require_family(DeviceFamily::Td3),
        Err(TargetError::FamilyMismatch {
            target: DeviceFamily::DonnerB1,
            session: DeviceFamily::Td3
        })
    );
    assert_eq!(
        td3.require_family(DeviceFamily::DonnerB1),
        Err(TargetError::FamilyMismatch {
            target: DeviceFamily::Td3,
            session: DeviceFamily::DonnerB1
        })
    );
}

#[test]
fn labels_and_slot_numbers() {
    assert_eq!(DeviceTarget::b1_slot(42).unwrap().label(), "B1-042");
    assert_eq!(
        DeviceTarget::b1_slot(42).unwrap().b1_slot_number(),
        Some(42)
    );
    assert_eq!(DeviceTarget::td3(0, 3, 1).unwrap().label(), "G1-P4B");
    assert_eq!(DeviceTarget::td3(0, 3, 1).unwrap().b1_slot_number(), None);
}
