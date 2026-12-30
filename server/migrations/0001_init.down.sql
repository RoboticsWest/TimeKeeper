DROP TABLE IF EXISTS
  secrets, logo, settings, notifications, session_rsvp_messages, session_rsvps, attendance,
  rfid_tags, sessions, locations, team_members, user_roles, role_permissions, roles, users CASCADE;
DROP FUNCTION IF EXISTS notify_change;
DROP TYPE IF EXISTS
  notification_status, notification_kind, rsvp_status, checkout_source, checkout_kind, member_type,
  resource, permission_level;
