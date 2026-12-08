# Borders

Borders as GeoJSON, for the country map and the place map's region frames, which draw only the borders a site supplies. None of these files is compiled into moss. The tests use them all, and `moss migrate` downloads `world.geojson` and `germany-states.geojson` from a fixed commit, for a site whose country map was made when moss carried its own borders. A change to either of the two therefore means a new commit and a new digest there.

- `world.geojson`: countries, with Natural Earth's admin-0 properties (`adm0_a3`, `name`, `name_long`, `name_en`, `formal_en`). `names` holds the other names and codes moss 0.15.30 knew a country by.
- `germany-states.geojson`: the states of one country, with Natural Earth's admin-1 properties (`iso_3166_2`, `adm0_a3`, `name`, `name_en`, `gn_name`).
- `ne-countries.geojson` and `ne-disputed.geojson`: three countries, and the whole breakaway and disputed areas layer, cut from Natural Earth 5.1.1 with its own spelling of the property names.

Coordinates are in degrees, rounded to the precision of the shapes they were cut from (1/100° for the countries, 1/1000° for the states).
