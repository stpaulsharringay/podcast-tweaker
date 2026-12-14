This is a Vercel serverless function that takes the Wordpress output of our RSS feed (ie, <https://stpaulsharringay.com/wp-content/uploads/podcast.xml>), and transforms it slightly to:
1. Include the passage reference in the episode title, as "Title (Passage)". The passage is the first line of the upstream `<description>` (the text before the first `<br>` or line break, with tags stripped and entities decoded, including the escaped form older episodes use). If that line is the "Watch online…" line, or there is no passage, the title is left as it is.
2. Put the speaker's name (the upstream `<itunes:author>`, trimmed) in the episode `<description>`, `<itunes:summary>` and `<itunes:subtitle>`, and leave `<itunes:author>` as it is. When there is no author, those fields are left as they are upstream. The "Watch online" link from the upstream description is dropped.

I've written this in Rust because I enjoy overcomplicating things. And the Rust RSS parser/generator seemed *way* better thought through than the JS one I found (although I'm sure there are better ones).

The Vercel function is aliased from <https://podcast.stpaulsharringay.com>.

Run the tests with `cargo test`.
