# This release waits for the newsletter service

The app uploads the readers of a Ghost import by itself, and holds a newsletter until they are on the service. Production does not take them yet. Released now, a newsletter to imported readers would fail and the readers would stay on the author's computer.

The route check beside this one shows only that the service's code is deployed. It cannot see these, so check each by hand on production:

- imports are turned on, with receipts and suppression history;
- newsletters go out through the new mail provider;
- the progress of a letter counts every reader, also when the letter was paused;
- one real letter reached every imported reader once.

Then delete this file on the release branch, with the evidence in the commit message. To release without the import, revert the commit that added this file.
