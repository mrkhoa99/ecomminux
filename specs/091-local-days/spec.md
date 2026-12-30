# Feature Specification: Local days for daily jobs

**Feature Branch**: `091-local-days`

**Created**: 2026-12-30

**Status**: Built. Written without separate approval

**Map code**: C19. **Needs**: F14 (scheduled jobs), C16 (time zones)

**Input**: "I think we should follow Magento for the cronjob when dealing with multi timezone." So the schedule keeps one time zone, and a job that needs local days runs every hour and looks for them.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The day of each channel (Priority: P1)

A developer writes a job that does something after midnight in each channel.

**Independent Test**: two channels whose days are always different, and a job that asks for new days.

**Acceptance Scenarios**:

1. **Given** channels in Tokyo and Paris, **When** it is midnight in Tokyo, **Then** the next run gets only Tokyo.
2. **Given** a clock that changes at midnight, **When** the job runs every hour, **Then** each day comes once.

### User Story 2 - Nothing is left out or done twice (Priority: P1)

**Independent Test**: fail for one channel, and start four workers at the same moment.

**Acceptance Scenarios**:

1. **Given** a job that fails for Tokyo, **When** it goes on, **Then** Paris is done, and Tokyo comes again.
2. **Given** a server that was down for three days, **When** it is back, **Then** the newest day comes once, and the job can see which one was done before.
3. **Given** four workers with the same day, **When** all want to do it, **Then** one does.

### Edge Cases

- **A new channel or a new job**: it begins with the next day.
- **A channel moves to the west**, where it is still yesterday: nothing comes until its day is new.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The schedule MUST keep one time zone for all times of the day.
- **FR-002**: A job MUST be able to ask in which channels a new local day has begun.
- **FR-003**: A day MUST be marked in the transaction of its work, and at most once.
- **FR-004**: A day that was missed or that failed MUST come again at the next run, as one with all newer ones.
- **FR-005**: Each job MUST have its own days.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a calculation of two years with a run every hour, each of ten time zones gets each day once, in the first two hours of the day.

## Assumptions

- No job of the platform needs this yet. Prices and promotions begin at an exact moment.
