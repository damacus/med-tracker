## ADDED Requirements

### Requirement: Review monitor photos

The application SHALL let a recorder check a cropped monitor photo against editable blood pressure values before saving.

#### Scenario: Recognised display

- **WHEN** a recorder chooses a photo with a recognisable display
- **THEN** the reviewed crop appears without an extra crop step
- **AND** pressure suggestions appear only after the recorder selects mmHg as the unit displayed on the monitor
- **AND** the recorder can adjust the crop or edit values before confirmation

#### Scenario: kPa or unknown display unit

- **WHEN** the monitor's pressure unit is unknown or the recorder selects kPa
- **THEN** the application leaves pressure values for manual entry in mmHg
- **AND** the recorder can still attach the reviewed crop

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
