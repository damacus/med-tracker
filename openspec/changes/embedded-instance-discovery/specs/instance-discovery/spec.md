# Spec Delta

## Purpose

Help people connect their mobile app to the right MedTracker server without sharing credentials.

## ADDED Requirements

### Requirement: Opt-in web advertisement
The server SHALL remain silent unless a web process has discovery explicitly enabled.

#### Scenario: Opt-in web advertisement
- **GIVEN** a deployment with discovery disabled or a worker process
- **WHEN** the process starts
- **THEN** it emits no announcement

### Requirement: HTTPS service record
An enabled web process SHALL advertise _medtracker._tcp with the HTTPS port, a neutral configurable name and only TXT v=1 and origin, then withdraws on graceful shutdown.

#### Scenario: HTTPS service record
- **GIVEN** an enabled web process with a valid configured HTTPS origin
- **WHEN** it serves traffic
- **THEN** it advertises _medtracker._tcp with the HTTPS port, a neutral configurable name and only TXT v=1 and origin, then withdraws on graceful shutdown

### Requirement: Safe failure
The server SHALL continue serving when discovery fails, without logging private data or falling back to HTTP.

#### Scenario: Safe failure
- **GIVEN** invalid configuration or unavailable multicast
- **WHEN** registration fails
- **THEN** web service continues without logging private data or falling back to HTTP

### Requirement: Desktop connection code
The signed-in desktop profile SHALL show the same canonical HTTPS origin in the QR and in readable text independently of Bonjour.

#### Scenario: Desktop connection code
- **GIVEN** a signed-in user and valid configured HTTPS origin
- **WHEN** the profile displays the connection code
- **THEN** the QR and readable address contain only the same origin including any non-default port regardless of request host or user, even with Bonjour off

### Requirement: Profile access
The server SHALL require profile authentication before rendering a connection code.

#### Scenario: Profile access
- **GIVEN** a signed-out visitor
- **WHEN** they request the profile
- **THEN** no authenticated profile or QR is rendered
