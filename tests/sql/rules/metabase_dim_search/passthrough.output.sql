SELECT
  count(
    distinct CASE
      WHEN `kwords`.`events_v1`.`name` = 'site_loaded' THEN `kwords`.`events_v1`.`visitor_id`
    END
  ) AS `count`
FROM
  `kwords`.`events_v1`
WHERE
  (
    `kwords`.`events_v1`.`time` >= `toStartOfMinute` ((`now64` (9) + INTERVAL -1 minute))
  )
  AND (
    `kwords`.`events_v1`.`time` < `toStartOfMinute` (`now64` (9))
  )
  AND (
    `kwords`.`events_v1`.`content_company_id` = '533228c0-093b-4353-8c03-467b79f5dba9'
  )
