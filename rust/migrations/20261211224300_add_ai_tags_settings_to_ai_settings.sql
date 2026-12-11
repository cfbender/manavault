-- Migration 20261211224300 (add_ai_tags_settings_to_ai_settings).
--
-- Lets users disable AI card tagging independently of deck analysis and
-- optionally have the main analysis model tag cards instead of a separate
-- OpenRouter decision model.

ALTER TABLE "ai_settings" ADD COLUMN "ai_tags_enabled" INTEGER DEFAULT true NOT NULL;
ALTER TABLE "ai_settings" ADD COLUMN "use_main_model_for_tags" INTEGER DEFAULT false NOT NULL;
