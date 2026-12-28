with recent as (select u.id, count(*) as n from users u left join orders o on o.user_id = u.id where o.at > 7 group by 1 having count(*) > 2)
select * from recent;
