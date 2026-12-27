-- Whether the phone page answers on every network. A page saved before this
-- answered on this computer alone, and stays there until the person allows more.
ALTER TABLE phone_page ADD COLUMN every_network INTEGER NOT NULL DEFAULT 0
    CHECK (every_network IN (0, 1));
