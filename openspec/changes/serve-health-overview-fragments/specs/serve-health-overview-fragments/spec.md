# Health overview fragments

## Purpose

Switching person fetches an entire layout and then keeps only the Health overview.

## ADDED Requirements

### Requirement: Health overview fragments

The Health overview SHALL support a private fragment response while keeping direct visits and all live checks intact.

#### Scenario: Expected behaviour
- **WHEN** the viewer switches to another authorised person
- **THEN** one non-navigation GET returns only that overview with the correct identity and no page shell or scripts

#### Scenario: Additional coverage
- **WHEN** a request loses access, targets the wrong person or receives a redirect
- **THEN** the client never installs mismatched content and preserves the appropriate access or navigation fallback
