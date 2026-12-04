/* PostgreSQL License; derived from Astra PostgreSQL 15.18-astra.se5.1 utils/elog.h.
 * Exact vendor development package SHA256:
 * 072e7a7595e3ddf3ba1522cd86572556dfba9f3a35a156c981c0e36bc03ac5f8
 * https://download.astralinux.ru/astra/stable/1.8_x86-64/repository-extended/pool/main/p/postgresql-15/
 * Only the vendor audit field and rejection-test fields are conditional here.
 */
typedef _Bool bool;
typedef struct MemoryContextData { int marker; } MemoryContextData;

typedef struct ErrorData
{
	int			elevel;			/* error level */
	bool		output_to_server;	/* will report to server log? */
	bool		output_to_client;	/* will report to client? */
	bool		hide_stmt;		/* true to prevent STATEMENT: inclusion */
	bool		hide_ctx;		/* true to prevent CONTEXT: inclusion */
	const char *filename;		/* __FILE__ of ereport() call */
	int			lineno;			/* __LINE__ of ereport() call */
	const char *funcname;		/* __func__ of ereport() call */
	const char *domain;			/* message domain */
	const char *context_domain; /* message domain for context message */
	int			sqlerrcode;		/* encoded ERRSTATE */
	char	   *message;		/* primary error message (translated) */
	char	   *detail;			/* detail error message */
	char	   *detail_log;		/* detail error message for server log only */
	char	   *hint;			/* hint message */
	char	   *context;		/* context message */
	char	   *backtrace;		/* backtrace */
	const char *message_id;		/* primary message's id (original string) */
	char	   *schema_name;	/* name of schema */
	char	   *table_name;		/* name of table */
	char	   *column_name;	/* name of column */
	char	   *datatype_name;	/* name of datatype */
	char	   *constraint_name;	/* name of constraint */
	int			cursorpos;		/* cursor index into query string */
	int			internalpos;	/* cursor index into internalquery */
	char	   *internalquery;	/* text of internally-generated query */
	int			saved_errno;	/* errno at entry */
#ifdef PGRX_TEST_PGAC_CONTEXT
#ifdef PGRX_TEST_WRONG_TYPE
    int pgac_context;
#else
    char *pgac_context;
#endif
#endif
#ifdef PGRX_TEST_UNKNOWN_FIELD
    int unhandled_vendor_field;
#endif

	/* context containing associated non-constant strings */
	struct MemoryContextData *assoc_context;
} ErrorData;
