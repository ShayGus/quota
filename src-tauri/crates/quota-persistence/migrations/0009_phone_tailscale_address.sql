-- The private address Quota set up with Tailscale: a name, with its port when
-- that is not 443. It is kept apart from the addresses a person typed, so
-- turning the page off knows there is an entry of its own to remove.
ALTER TABLE phone_page ADD COLUMN tailscale_address TEXT;
