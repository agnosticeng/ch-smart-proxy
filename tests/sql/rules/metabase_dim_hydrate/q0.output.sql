SELECT
  `sites__via__content_site_id`.`name` AS `sites__via__content_site_id__name`,
  `tmp`.`content_site_id` AS `content_site_id`,
  `tmp`.`count` AS `count`
FROM
  (
    SELECT
      `kwords`.`events_v1`.`content_site_id` AS `content_site_id`,
      COUNT(*) AS `count`
    FROM
      `kwords`.`events_v1`
    WHERE
      (
        `kwords`.`events_v1`.`time` >= `toStartOfDay` (`now64` (9))
      )
      AND (
        `kwords`.`events_v1`.`time` < `toStartOfDay` ((`now64` (9) + INTERVAL 1 day))
      )
      AND (
        `kwords`.`events_v1`.`content_company_id` = '533228c0-093b-4353-8c03-467b79f5dba9'
      )
    GROUP BY
      `kwords`.`events_v1`.`content_site_id`
    ORDER BY
      `count` DESC,
      `kwords`.`events_v1`.`content_site_id` ASC
    LIMIT
      10
  ) AS `tmp`
  LEFT JOIN (
    SELECT
      `kwords`.`sites`.`id` AS `id`,
      `kwords`.`sites`.`name` AS `name`,
      `kwords`.`sites`.`company_id` AS `company_id`
    FROM
      `kwords`.`sites`
  ) AS `sites__via__content_site_id` ON `tmp`.`content_site_id` = `sites__via__content_site_id`.`id`
ORDER BY
  `count` DESC,
  `sites__via__content_site_id`.`name` ASC
