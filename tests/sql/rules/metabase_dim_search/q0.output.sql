SELECT
  `kwords`.`companies`.`id` AS `table_9__content_company_id`,
  `kwords`.`companies`.`name` AS `p`
FROM
  `kwords`.`companies`
WHERE
  `positionCaseInsensitiveUTF8` (`kwords`.`companies`.`name`, 'rew') > 0
GROUP BY
  `kwords`.`companies`.`id`,
  `kwords`.`companies`.`name`
ORDER BY
  `kwords`.`companies`.`name` ASC,
  `kwords`.`companies`.`id` ASC
LIMIT
  1000
