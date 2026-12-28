## ADDED Requirements

### Requirement: Review monitor photos

The application SHALL let a recorder check a cropped monitor photo against editable blood pressure values before saving.

#### Scenario: Recognised display

- **WHEN** a recorder chooses a photo with a recognisable display
- **THEN** the reviewed crop and suggested values appear together without an extra crop step
- **AND** the recorder can adjust the crop or edit values before confirmation

#### Scenario: Unclear display

- **WHEN** recognition is uncertain
- **THEN** the recorder can type missing values and retain the crop

### Requirement: Check a saved reading

The application SHALL disclose the saved crop only under the current reading's access rules.

#### Scenario: Appointment

- **WHEN** a viewer explicitly selects photos for a measurement PDF
- **THEN** only current visible included blood pressure readings have their photos appended

#### Scenario: Deletion

- **WHEN** a reading is deleted
- **THEN** its photo is removed and replay cannot restore it
