use super::*;

fn rec(t: &str, name: &str, value: &str) -> DnsRecord {
    DnsRecord { record_type: t.into(), name: name.into(), value: value.into(), ttl: None }
}

struct Nothing;
impl Lookup for Nothing {
    fn addrs(&self, _: &str) -> Vec<String> {
        Vec::new()
    }
}

#[test]
fn the_address_and_www_records_are_always_looked_up_even_when_the_lookup_fails() {
    let rows = [rec("A", "@", "203.0.113.7"), rec("CNAME", "www", "sites.mosspub.com"), rec("TXT", "_x.www", "t")];
    let checks = check_records("example.com", &rows, CdnStatus::Active, &Nothing);
    assert_eq!(checks.iter().map(|c| (c.checked_by, c.done)).collect::<Vec<_>>(), [("dns", false), ("dns", false), ("hosting service", true)]);
}
