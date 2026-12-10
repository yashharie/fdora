UPDATE restaurant_settings
SET restaurant_name = 'Foodora Restaurant'
WHERE singleton_id = 1 AND restaurant_name IN ('F DORA Restaurant', 'F DORA');
