# Report a vulnerability in Myr apps

**Keep the details private.** Avoid issues, pull requests, comments and
public patches, even to request a reporting channel.

1. In the affected repository, open **Security**. If **Report a vulnerability**
   is available, confirm the destination and that the report is private before
   submitting.
2. If that option is missing, use an existing private channel only if the
   owner has designated it for security reports. If you have no verified
   channel, **keep the report offline and check this policy again later**.
   Do not guess an address from commit metadata.

## What to include

Give the affected app and its locked Myr revision, the source revision,
platform, impact and a minimal example using fictional data. Explain
what the user must do to trigger it and any workaround you have verified.
For file handling, describe which files could be read or changed.
Keep credentials, personal paths, real documents and raw terminal recordings
out of the report.

If the problem appears to be in Myr, include the app steps in one private report.
The repository owner coordinates investigation and fixes across the two
projects. Only the owner can authorize disclosure.
The [release policy](docs/release-policy.md) describes the maintenance scope.
For ordinary bugs, see [Support](SUPPORT.md).
