[@symbiosis-lab/moss-api](../../README.md) / [index](../README.md) / DnsTarget

# Interface: DnsTarget

DNS configuration provided by deploy plugins

Plugins are responsible for generating the appropriate DNS records
for their platform, written for a whole domain such as `example.com`. For a
name inside one, such as `blog.example.com`, moss uses the target of the
`www` CNAME as the name's own and leaves the "@" rows out.

## Properties

### records

```ts
records: DnsRecord[];
```

List of DNS records to configure
