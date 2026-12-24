create table clans (id int primary key, tag varchar(8) not null unique);
create table players (
  id int primary key,
  name varchar(16) not null,
  clan int,
  password varchar(80),
  foreign key (clan) references clans (id)
);
create index by_name on players (name, clan);
create view rich as select name from players where clan is not null;
insert into clans values (1, 'RED');
insert into players values (1, 'Ann', 1, 'x'), (2, 'Bob', null, 'y'), (3, 'Zoë', null, null), (4, 'Max', 1, null);
