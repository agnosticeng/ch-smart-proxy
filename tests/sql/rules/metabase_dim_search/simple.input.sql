SELECT
    `table_9`.`content_company_id` AS `table_9__content_company_id`,
    `kwords`.`companies`.`name` AS `p`
FROM
    `kwords`.`companies`
LEFT JOIN (
    SELECT
        `kwords`.`events_v1`.`time` AS `time`,
        `kwords`.`events_v1`.`name` AS `name`,
        `kwords`.`events_v1`.`visitor_id` AS `visitor_id`,
        `kwords`.`events_v1`.`visitor_device_kind` AS `visitor_device_kind`,
        `kwords`.`events_v1`.`visitor_device_name` AS `visitor_device_name`,
        `kwords`.`events_v1`.`visitor_device_brand` AS `visitor_device_brand`,
        `kwords`.`events_v1`.`visitor_device_model` AS `visitor_device_model`,
        `kwords`.`events_v1`.`visitor_geo_country_code` AS `visitor_geo_country_code`,
        `kwords`.`events_v1`.`visitor_geo_country_geonameid` AS `visitor_geo_country_geonameid`,
        `kwords`.`events_v1`.`visitor_geo_region_code` AS `visitor_geo_region_code`,
        `kwords`.`events_v1`.`visitor_geo_region_geonameid` AS `visitor_geo_region_geonameid`,
        `kwords`.`events_v1`.`visitor_geo_city_name` AS `visitor_geo_city_name`,
        `kwords`.`events_v1`.`visitor_geo_city_geonameid` AS `visitor_geo_city_geonameid`,
        `kwords`.`events_v1`.`visitor_os_name` AS `visitor_os_name`,
        `kwords`.`events_v1`.`visitor_os_version` AS `visitor_os_version`,
        `kwords`.`events_v1`.`visitor_browser_family` AS `visitor_browser_family`,
        `kwords`.`events_v1`.`visitor_browser_version` AS `visitor_browser_version`,
        `kwords`.`events_v1`.`content_domain` AS `content_domain`,
        `kwords`.`events_v1`.`content_path` AS `content_path`,
        `kwords`.`events_v1`.`content_referer` AS `content_referer`,
        `kwords`.`events_v1`.`content_referer_source` AS `content_referer_source`,
        `kwords`.`events_v1`.`content_referer_medium` AS `content_referer_medium`,
        `kwords`.`events_v1`.`content_company_id` AS `content_company_id`,
        `kwords`.`events_v1`.`content_site_id` AS `content_site_id`,
        `kwords`.`events_v1`.`content_placement_id` AS `content_placement_id`,
        `kwords`.`events_v1`.`content_placement_ids` AS `content_placement_ids`,
        `kwords`.`events_v1`.`content_utm_source` AS `content_utm_source`,
        `kwords`.`events_v1`.`content_utm_medium` AS `content_utm_medium`,
        `kwords`.`events_v1`.`content_utm_campaign` AS `content_utm_campaign`,
        `kwords`.`events_v1`.`content_utm_term` AS `content_utm_term`,
        `kwords`.`events_v1`.`content_utm_content` AS `content_utm_content`,
        `kwords`.`events_v1`.`ad_demand_source_type` AS `ad_demand_source_type`,
        `kwords`.`events_v1`.`ad_ssp_code` AS `ad_ssp_code`,
        `kwords`.`events_v1`.`ad_selected_content_keyword` AS `ad_selected_content_keyword`,
        `kwords`.`events_v1`.`ad_creative_id` AS `ad_creative_id`,
        `kwords`.`events_v1`.`ad_unit_type` AS `ad_unit_type`,
        `kwords`.`events_v1`.`ad_creative_width` AS `ad_creative_width`,
        `kwords`.`events_v1`.`ad_creative_height` AS `ad_creative_height`,
        `kwords`.`events_v1`.`context_attempt_id` AS `context_attempt_id`,
        `kwords`.`events_v1`.`context_error_message` AS `context_error_message`,
        `kwords`.`events_v1`.`context_retry_no_match` AS `context_retry_no_match`,
        `kwords`.`events_v1`.`context_time_since_script_load_ms` AS `context_time_since_script_load_ms`,
        `kwords`.`events_v1`.`context_kwords_ready` AS `context_kwords_ready`,
        `kwords`.`events_v1`.`context_ad_renderer` AS `context_ad_renderer`,
        `kwords`.`events_v1`.`context_popup_visible_duration_ms` AS `context_popup_visible_duration_ms`,
        `kwords`.`events_v1`.`context_no_match_reason` AS `context_no_match_reason`,
        `kwords`.`events_v1`.`context_redirection_trigger` AS `context_redirection_trigger`,
        `kwords`.`events_v1`.`context_demo_id` AS `context_demo_id`,
        `kwords`.`events_v1`.`context_simulation_id` AS `context_simulation_id`
    FROM `kwords`.`events_v1`
) AS `table_9`
ON `kwords`.`companies`.`id` = `table_9`.`content_company_id`
WHERE (
    (`table_9`.`content_company_id` IS NOT NULL)
    AND (`notEmpty`(`table_9`.`content_company_id`) = 1))
    AND (`positionCaseInsensitiveUTF8`(`kwords`.`companies`.`name`, 'rew') > 0)
GROUP BY `table_9`.`content_company_id`, `kwords`.`companies`.`name`
ORDER BY `kwords`.`companies`.`name` ASC, `table_9`.`content_company_id`
ASC LIMIT 1000
